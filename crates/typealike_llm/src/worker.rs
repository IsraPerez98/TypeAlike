//! The thread that owns llama.cpp: the backend, the loaded model and each completion.

mod backend_dlls;
mod correction;
mod drafter;
mod generation;
mod loaded_model;
mod logits;
mod model_params;
mod pieces;
mod prompt_cache;
#[cfg(feature = "suggestion-log")]
mod suggestion_log;
#[cfg(test)]
mod test_support;
mod words;

use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::thread;
use std::time::{Duration, Instant};

use llama_cpp_2::llama_backend::LlamaBackend;
use llama_cpp_2::model::LlamaModel;
use llama_cpp_2::model::params::LlamaModelParams;
use llama_cpp_2::{LlamaCppError, LlamaModelLoadError, LogOptions, send_logs_to_tracing};
use typealike_core::hub::{ByteSize, ModelFile};
use typealike_core::inference::{
    Backend, CpuCores, DRAFTER_MEMORY, InferenceError, InferenceEvent, InferenceEventSink, InferenceRequest,
};

use crate::worker::backend_dlls::BackendDlls;
use crate::worker::drafter::is_drafter_of;
use crate::worker::generation::{Limits, Progress};
use crate::worker::loaded_model::LoadedModel;
pub(crate) use crate::worker::model_params::PromptBatch;
use crate::worker::model_params::{
    ContextSetup, DrafterUse, PassedFits, drafter_params, free_gpu_memory, log_devices, model_params,
};

/// The time without a request after which the worker frees the context of a model on a GPU: its
/// cache of the last prompt and its compute buffers. The next request makes the context again.
const CONTEXT_IDLE_TIMEOUT: Duration = Duration::from_mins(1);

/// A request and where its event goes.
pub(crate) struct Job {
    request: InferenceRequest,
    reply: Reply,
    /// When the runner got the request, for the time that it waited in the queue.
    #[cfg(feature = "suggestion-log")]
    submitted: Instant,
}

impl Job {
    /// Makes the job of `request`, whose events go to `sink`.
    pub(crate) fn new(request: InferenceRequest, sink: InferenceEventSink) -> Self {
        let reply = Reply {
            failure: failure_answer(&request).map(Box::new),
            sink,
        };
        Self {
            request,
            reply,
            #[cfg(feature = "suggestion-log")]
            submitted: Instant::now(),
        }
    }
}

/// Where the events of a request go. A request that gets no answer before its reply drops, such as
/// a request that runs or waits in the queue when the worker panics, gets a failure as its answer.
struct Reply {
    sink: InferenceEventSink,
    /// The answer that the drop sends, until the request gets its answer.
    failure: Option<Box<InferenceEvent>>,
}

impl Reply {
    fn answer(&mut self, event: InferenceEvent) {
        self.failure = None;
        (self.sink)(event);
    }
}

impl Drop for Reply {
    fn drop(&mut self) {
        if let Some(failure) = self.failure.take() {
            (self.sink)(*failure);
        }
    }
}

/// The answer to `request` when the worker fails before it answers, or `None` for a request that
/// gets no answer.
fn failure_answer(request: &InferenceRequest) -> Option<InferenceEvent> {
    match request {
        InferenceRequest::Load { file, .. } => Some(InferenceEvent::Loaded {
            file: file.clone(),
            result: Err(InferenceError::Failed),
        }),
        InferenceRequest::Complete { .. } => Some(InferenceEvent::Completed(Err(InferenceError::Failed))),
        InferenceRequest::ReadGpuMemory { backend } => Some(InferenceEvent::GpuMemory {
            backend: *backend,
            result: Err(InferenceError::Failed),
        }),
        InferenceRequest::Unload => None,
    }
}

/// What a wait for the next job with a time limit gives.
enum Waited {
    Job(Job),
    /// No job came before the time limit.
    Idle,
    /// Every sender is gone.
    Closed,
}

/// The jobs that wait.
struct JobQueue<'jobs> {
    jobs: &'jobs Receiver<Job>,
    /// The jobs that come before the jobs in `jobs`, oldest first: the jobs that a step looked at
    /// or gave back.
    received: VecDeque<Job>,
    /// What the records of the completions keep from one completion to the next, also after
    /// another model loads.
    #[cfg(feature = "suggestion-log")]
    log: suggestion_log::CompletionLog,
}

impl<'jobs> JobQueue<'jobs> {
    fn new(jobs: &'jobs Receiver<Job>) -> Self {
        Self {
            jobs,
            received: VecDeque::new(),
            #[cfg(feature = "suggestion-log")]
            log: suggestion_log::CompletionLog::default(),
        }
    }

    /// Waits for the next job. Returns `None` when every sender is gone.
    fn next(&mut self) -> Option<Job> {
        self.received.pop_front().or_else(|| self.jobs.recv().ok())
    }

    /// Waits at most `limit` for the next job.
    fn next_within(&mut self, limit: Duration) -> Waited {
        if let Some(job) = self.received.pop_front() {
            return Waited::Job(job);
        }
        match self.jobs.recv_timeout(limit) {
            Ok(job) => Waited::Job(job),
            Err(RecvTimeoutError::Timeout) => Waited::Idle,
            Err(RecvTimeoutError::Disconnected) => Waited::Closed,
        }
    }

    /// Makes `job` the next job again.
    fn give_back(&mut self, job: Job) {
        self.received.push_front(job);
    }

    /// Whether a job waits. It keeps the job that it receives as the next job.
    fn has_waiting_job(&mut self) -> bool {
        if self.received.is_empty() {
            self.received.extend(self.jobs.try_recv());
        }
        !self.received.is_empty()
    }

    /// Whether the next job, which a step looked at or gave back, unloads the model. It receives no
    /// job.
    fn is_unload_next(&self) -> bool {
        self.received
            .front()
            .is_some_and(|job| matches!(job.request, InferenceRequest::Unload))
    }

    /// Whether a job that loads or unloads a model waits, anywhere in the queue, so that the loaded
    /// model goes before that job runs. It keeps each job that it receives, in order.
    fn has_waiting_model_change(&mut self) -> bool {
        self.received.extend(self.jobs.try_iter());
        self.received.iter().any(|job| {
            matches!(
                job.request,
                InferenceRequest::Load { .. } | InferenceRequest::Unload
            )
        })
    }

    /// Whether the next job, if one waits, completes text for `sink`, so that it replaces the
    /// completion for `sink` that runs now. It keeps the job that it receives as the next job.
    fn has_newer_completion(&mut self, sink: &InferenceEventSink) -> bool {
        self.has_waiting_job()
            && self.received.front().is_some_and(|job| {
                matches!(job.request, InferenceRequest::Complete { .. }) && Arc::ptr_eq(&job.reply.sink, sink)
            })
    }
}

/// Runs each job in order until every sender is gone. A model on the CPU runs on threads for
/// `cpu_cores`, or on the threads of llama.cpp when the cores are unknown. Each prompt decode takes
/// at most the tokens of `prompt_batch`.
pub(crate) fn run(
    locate_model: &dyn Fn(&ModelFile) -> Option<PathBuf>,
    cpu_cores: Option<CpuCores>,
    prompt_batch: PromptBatch,
    jobs: &Receiver<Job>,
) {
    let mut queue = JobQueue::new(jobs);
    let mut llama = None;
    let mut backend_dlls = BackendDlls::of_program_in(program_folder().as_deref(), Path::is_dir);
    let mut passed_fits = PassedFits::default();
    while let Some(Job {
        request, mut reply, ..
    }) = queue.next()
    {
        match request {
            InferenceRequest::Load { file, backend } => {
                let batch_tokens = prompt_batch.tokens_on(backend);
                tracing::info!(
                    repo = %file.repo,
                    name = %file.name,
                    ?backend,
                    batch_tokens,
                    "loading a model"
                );
                let started = Instant::now();
                let drafter_path = drafter_path(&file, backend, locate_model);
                let loaded = load_with_drafter(
                    &mut llama,
                    &mut backend_dlls,
                    &mut passed_fits,
                    locate_model(&file),
                    drafter_path,
                    backend,
                    batch_tokens,
                )
                .inspect(|_| tracing::info!(duration = ?started.elapsed(), "loaded the model"))
                .inspect_err(|error| tracing::warn!(?error, "failed to load the model"));
                #[cfg(feature = "suggestion-log")]
                suggestion_log::loaded(&file, backend, started.elapsed(), loaded.as_ref().err());
                match (loaded, &llama) {
                    (Ok((model, drafter)), Some(llama)) => {
                        let setup = ContextSetup::on(backend, cpu_cores, batch_tokens);
                        let mut loaded_model = LoadedModel::new(llama, &model, drafter.as_ref(), setup);
                        loaded_model.warm_up(&mut || queue.has_waiting_job());
                        reply.answer(InferenceEvent::Loaded { file, result: Ok(()) });
                        serve(
                            &mut loaded_model,
                            &mut queue,
                            &mut backend_dlls,
                            context_idle_timeout(backend),
                        );
                        // The log line of an unload comes only after the model and its context go.
                        drop(loaded_model);
                        drop(drafter);
                        drop(model);
                        if queue.is_unload_next() {
                            tracing::info!("unloaded the model");
                        }
                    }
                    (loaded, _) => reply.answer(InferenceEvent::Loaded {
                        file,
                        result: loaded.map(drop),
                    }),
                }
            }
            InferenceRequest::Complete { .. } => {
                reply.answer(InferenceEvent::Completed(Err(InferenceError::NoModel)));
            }
            InferenceRequest::Unload => {
                #[cfg(feature = "suggestion-log")]
                suggestion_log::unloaded();
            }
            InferenceRequest::ReadGpuMemory { backend } => {
                let result = read_gpu_memory(&mut llama, &mut backend_dlls, backend);
                reply.answer(InferenceEvent::GpuMemory { backend, result });
            }
        }
    }
}

/// Loads the model at `path` on `backend` without a drafter, as [`load_with_drafter`] does.
#[cfg(test)]
fn load(
    llama: &mut Option<LlamaBackend>,
    path: Option<PathBuf>,
    backend: Backend,
    batch_tokens: u32,
) -> Result<LlamaModel, InferenceError> {
    load_with_drafter(
        llama,
        &mut BackendDlls::found_by_llama_cpp(),
        &mut PassedFits::default(),
        path,
        None,
        backend,
        batch_tokens,
    )
    .map(|(model, _)| model)
}

/// Loads the model at `path` on `backend`, for a context that decodes `batch_tokens` at a time. On
/// another thread at the same time, it loads the drafter at `drafter_path`, so that the drafter
/// adds little time to the load. It starts llama.cpp in `llama` with the backends of `backend` in
/// `backend_dlls` first, as [`start_backend`] does. The model runs without the drafter when the
/// drafter fails to load or does not fit it. The check that the model fits in the GPU uses and
/// fills `passed_fits`, as [`params_with_room_for`] tells.
fn load_with_drafter(
    llama: &mut Option<LlamaBackend>,
    backend_dlls: &mut BackendDlls,
    passed_fits: &mut PassedFits,
    path: Option<PathBuf>,
    drafter_path: Option<PathBuf>,
    backend: Backend,
    batch_tokens: u32,
) -> Result<(LlamaModel, Option<LlamaModel>), InferenceError> {
    let path = path
        .filter(|path| path.is_file())
        .ok_or(InferenceError::ModelMissing)?;
    let llama = start_backend(llama, backend_dlls, backend)?;
    let (params, drafter_path) =
        params_with_room_for(passed_fits, drafter_path, &path, backend, batch_tokens)?;
    thread::scope(|scope| {
        let loading_drafter =
            drafter_path.map(|drafter_path| scope.spawn(move || load_drafter(llama, &drafter_path, backend)));
        let model =
            LlamaModel::load_from_file(llama, &path, &params).map_err(|error: LlamaModelLoadError| {
                tracing::warn!(%error, "failed to load a model");
                InferenceError::ModelInvalid
            })?;
        let drafter = loading_drafter
            .and_then(|loading| loading.join().ok().flatten())
            .filter(|drafter| {
                let fits = is_drafter_of(drafter, &model);
                if !fits {
                    tracing::warn!("the drafter does not fit the model, so the model runs without it");
                }
                fits
            });
        Ok((model, drafter))
    })
}

/// Returns the parameters that load the model at `path` on `backend` and leave GPU memory free for
/// the drafter at `drafter_path`, with that path. When the model fits in the GPU only without the
/// drafter, it returns no drafter path, so that the model loads without the drafter. A check of
/// the fit that passed before with no more free GPU memory than now, in `passed_fits`, does not
/// run again.
fn params_with_room_for(
    passed_fits: &mut PassedFits,
    drafter_path: Option<PathBuf>,
    path: &Path,
    backend: Backend,
    batch_tokens: u32,
) -> Result<(LlamaModelParams, Option<PathBuf>), InferenceError> {
    if drafter_path.is_some() {
        match model_params(path, backend, batch_tokens, DRAFTER_MEMORY, passed_fits) {
            Err(InferenceError::ModelTooLarge) => {
                tracing::warn!("the model fits in the GPU only without its drafter, so it runs without it");
            }
            params => return Ok((params?, drafter_path)),
        }
    }
    Ok((
        model_params(path, backend, batch_tokens, ByteSize(0), passed_fits)?,
        None,
    ))
}

/// Returns the path of the drafter of the model of `file`, when the model runs with a drafter on
/// `backend` and `locate_model` finds the file of the drafter.
fn drafter_path(
    file: &ModelFile,
    backend: Backend,
    locate_model: &dyn Fn(&ModelFile) -> Option<PathBuf>,
) -> Option<PathBuf> {
    if DrafterUse::on(backend) == DrafterUse::Off {
        return None;
    }
    locate_model(&file.drafter()?).filter(|path| path.is_file())
}

/// Loads the drafter at `path` on `backend`. Returns `None` when it fails to load, so that the
/// model runs without it.
fn load_drafter(llama: &LlamaBackend, path: &Path, backend: Backend) -> Option<LlamaModel> {
    let params = drafter_params(backend).ok()?;
    let started = Instant::now();
    let drafter = LlamaModel::load_from_file(llama, path, &params)
        .inspect_err(
            |error| tracing::warn!(%error, "failed to load the drafter, so the model runs without it"),
        )
        .ok()?;
    tracing::info!(duration = ?started.elapsed(), "loaded the drafter");
    Some(drafter)
}

/// Reads the free memory of the GPU that runs `backend`. For a GPU backend, it first starts
/// llama.cpp in `llama` with the backends of `backend` in `backend_dlls`, as [`start_backend`]
/// does.
fn read_gpu_memory(
    llama: &mut Option<LlamaBackend>,
    backend_dlls: &mut BackendDlls,
    backend: Backend,
) -> Result<ByteSize, InferenceError> {
    if backend == Backend::Cpu {
        return Err(InferenceError::BackendUnavailable);
    }
    start_backend(llama, backend_dlls, backend)?;
    free_gpu_memory(backend)
}

/// Starts llama.cpp in `llama` with the backends that a load on `backend` needs, from
/// `backend_dlls`. When llama.cpp started before, it adds the backends of `backend` that did not
/// load before. When `backend_dlls` gives no folder, llama.cpp loads each backend that it finds.
fn start_backend<'llama>(
    llama: &'llama mut Option<LlamaBackend>,
    backend_dlls: &mut BackendDlls,
    backend: Backend,
) -> Result<&'llama LlamaBackend, InferenceError> {
    if llama.is_some() {
        add_backends(backend_dlls, backend);
    } else {
        send_logs_to_tracing(LogOptions::default());
        load_backend_dlls(backend_dlls, backend);
        let started = LlamaBackend::init().map_err(|error: LlamaCppError| {
            tracing::error!(%error, "failed to start llama.cpp");
            InferenceError::Failed
        })?;
        *llama = Some(started);
        log_devices();
    }
    Ok(llama.as_ref().expect("the backend started above"))
}

/// Adds the backends that a load on `backend` needs and that did not load before to the started
/// llama.cpp, and logs the devices when a backend loaded.
fn add_backends(backend_dlls: &mut BackendDlls, backend: Backend) {
    if load_backend_dlls(backend_dlls, backend) {
        log_devices();
    }
}

/// Loads the folders of `backend_dlls` that a load on `backend` needs and that did not load
/// before. Returns whether a folder loaded.
fn load_backend_dlls(backend_dlls: &mut BackendDlls, backend: Backend) -> bool {
    let mut is_loaded = false;
    for folder in backend_dlls.folders_to_load(backend) {
        is_loaded |= load_backend_folder(&folder);
    }
    is_loaded
}

/// Loads the best DLL of each backend in `folder`, and returns whether the folder exists.
/// llama.cpp finds the DLLs that a backend DLL loads, such as `ggml-base.dll` and the CUDA
/// runtime, next to the program.
#[cfg(any(feature = "vulkan", feature = "cuda"))]
fn load_backend_folder(folder: &Path) -> bool {
    if !folder.is_dir() {
        tracing::info!(folder = %folder.display(), "the program has no llama.cpp backend in this folder");
        return false;
    }
    if folder.to_str().is_none() {
        tracing::warn!(folder = %folder.display(), "llama.cpp cannot load a folder whose path is not Unicode");
        return false;
    }
    tracing::info!(folder = %folder.display(), "loading the llama.cpp backend of a folder");
    llama_cpp_2::llama_backend::load_backends_from_path(folder);
    true
}

/// A build without the GPU features has the CPU backend of llama.cpp in the program, and no
/// backend DLLs.
#[cfg(not(any(feature = "vulkan", feature = "cuda")))]
fn load_backend_folder(_folder: &Path) -> bool {
    false
}

/// Returns the folder of the running program, or `None` when Windows or macOS does not give it.
fn program_folder() -> Option<PathBuf> {
    let program = std::env::current_exe()
        .inspect_err(|error| tracing::warn!(%error, "cannot find the folder of the program"))
        .ok()?;
    program.parent().map(Path::to_path_buf)
}

/// Runs the completions and the reads of GPU memory for the `loaded` model until a job loads or
/// unloads a model. It gives the job that loads or unloads back to `queue`, so the model is gone
/// before the next model loads. A completion with such a job behind it does not run: it answers
/// with [`InferenceError::Superseded`], because that job drops the model of the completion. After
/// the answer of a preparation (a completion of 0 tokens), it warms up the decodes of added tokens
/// when no job waits, as [`LoadedModel::warm_up_added_tokens`] tells. It frees the context when no
/// job comes for `idle_timeout`. A read of GPU memory first adds the backends of its backend from
/// `backend_dlls`.
fn serve(
    loaded: &mut LoadedModel<'_>,
    queue: &mut JobQueue<'_>,
    backend_dlls: &mut BackendDlls,
    idle_timeout: Option<Duration>,
) {
    while let Some(mut job) = next_job_for(loaded, queue, idle_timeout) {
        let InferenceRequest::Complete {
            prompt,
            max_tokens,
            word_bias,
            next_word_bias,
            min_log_probability,
            typo_check,
            finished_word_fix,
            sentence_end,
            line_after,
            dictionary_guesses,
            masked_chars: _,
        } = &job.request
        else {
            if let InferenceRequest::ReadGpuMemory { backend } = job.request {
                add_backends(backend_dlls, backend);
                let result = free_gpu_memory(backend);
                job.reply.answer(InferenceEvent::GpuMemory { backend, result });
                continue;
            }
            queue.give_back(job);
            return;
        };
        #[cfg(feature = "suggestion-log")]
        let _completion = queue.log.start_completion();
        #[cfg(feature = "suggestion-log")]
        let started = Instant::now();
        let result = if queue.has_waiting_model_change() {
            tracing::debug!("skipped a completion, because a load or an unload of a model waits");
            Err(InferenceError::Superseded)
        } else {
            let sink = &job.reply.sink;
            let mut progress = Progress {
                is_outdated: &mut || queue.has_newer_completion(sink),
                send_partial: &mut |text| sink(InferenceEvent::Partial(text)),
            };
            let limits = Limits {
                max_added: usize::try_from(max_tokens.0).expect("a u32 fits in usize"),
                min_log_probability: *min_log_probability,
                typo_check: *typo_check,
                finished_word_fix: *finished_word_fix,
                sentence_end: *sentence_end,
                line_after: line_after.as_bytes(),
                guesses: &dictionary_guesses.0,
            };
            let token_bias = loaded.token_bias(word_bias.as_ref(), next_word_bias);
            loaded.complete(prompt, limits, &token_bias, &mut progress)
        };
        #[cfg(feature = "suggestion-log")]
        queue.log.completed(
            &job.request,
            result.as_ref(),
            suggestion_log::Timing {
                queue_wait: started.duration_since(job.submitted),
                duration: started.elapsed(),
                prefill: loaded.take_prefill(),
            },
        );
        job.reply.answer(InferenceEvent::Completed(
            result.map(|(completion, _)| completion),
        ));
        if max_tokens.0 == 0 {
            loaded.warm_up_added_tokens(&mut || queue.has_waiting_job());
        }
    }
}

/// Returns the time without a job after which the worker frees the context of a model on
/// `backend`, or `None` when it keeps the context. On the CPU, the next completion would decode
/// its whole prompt again, which takes seconds on a slow CPU, and the context holds little memory.
fn context_idle_timeout(backend: Backend) -> Option<Duration> {
    match backend {
        Backend::Vulkan | Backend::Cuda | Backend::Metal => Some(CONTEXT_IDLE_TIMEOUT),
        Backend::Cpu => None,
    }
}

/// Waits for the next job for `loaded`, and frees the context of `loaded` when no job comes for
/// `idle_timeout`. Returns `None` when every sender is gone.
fn next_job_for(
    loaded: &mut LoadedModel<'_>,
    queue: &mut JobQueue<'_>,
    idle_timeout: Option<Duration>,
) -> Option<Job> {
    let Some(idle_timeout) = idle_timeout else {
        return queue.next();
    };
    match queue.next_within(idle_timeout) {
        Waited::Job(job) => Some(job),
        Waited::Closed => None,
        Waited::Idle => {
            loaded.free_context();
            #[cfg(feature = "suggestion-log")]
            suggestion_log::freed_context();
            queue.next()
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc;

    use typealike_core::MaskedChars;
    use typealike_core::inference::{
        DictionaryGuesses, NextWordBias, Prompt, SentenceEnd, TokenCount, TypoCheck,
    };

    use super::*;

    fn sink() -> InferenceEventSink {
        Arc::new(|_| {})
    }

    fn complete_request() -> InferenceRequest {
        InferenceRequest::Complete {
            prompt: Prompt("Dear".to_owned()),
            max_tokens: TokenCount(4),
            word_bias: None,
            next_word_bias: NextWordBias::default(),
            min_log_probability: None,
            typo_check: TypoCheck::Off,
            finished_word_fix: None,
            sentence_end: SentenceEnd::Continue,
            line_after: String::new(),
            dictionary_guesses: DictionaryGuesses::default(),
            masked_chars: MaskedChars::default(),
        }
    }

    fn load_request() -> InferenceRequest {
        InferenceRequest::Load {
            file: ModelFile {
                repo: "test/model".to_owned(),
                name: "model.gguf".to_owned(),
            },
            backend: Backend::Cuda,
        }
    }

    fn gpu_memory_request() -> InferenceRequest {
        InferenceRequest::ReadGpuMemory {
            backend: Backend::Cuda,
        }
    }

    /// Returns the queue of the jobs of `requests`, oldest first, with no sender.
    fn queue_of(requests: Vec<InferenceRequest>) -> Receiver<Job> {
        let (sender, jobs) = mpsc::channel();
        for request in requests {
            sender
                .send(Job::new(request, sink()))
                .expect("the queue receives jobs");
        }
        jobs
    }

    fn has_waiting_model_change(waiting: Vec<InferenceRequest>) -> bool {
        JobQueue::new(&queue_of(waiting)).has_waiting_model_change()
    }

    fn has_newer_completion(
        waiting: InferenceRequest,
        waiting_sink: &InferenceEventSink,
        running_sink: &InferenceEventSink,
    ) -> bool {
        let (sender, jobs) = mpsc::channel();
        sender
            .send(Job::new(waiting, Arc::clone(waiting_sink)))
            .expect("the queue receives jobs");
        JobQueue::new(&jobs).has_newer_completion(running_sink)
    }

    #[test]
    fn only_gpu_backends_free_the_context_of_an_idle_model() {
        let backends = [Backend::Metal, Backend::Vulkan, Backend::Cuda, Backend::Cpu];

        let timeouts = backends.map(context_idle_timeout);

        assert_eq!(
            timeouts,
            [
                Some(CONTEXT_IDLE_TIMEOUT),
                Some(CONTEXT_IDLE_TIMEOUT),
                Some(CONTEXT_IDLE_TIMEOUT),
                None,
            ]
        );
    }

    #[test]
    fn only_a_waiting_completion_for_the_same_sink_is_newer() {
        let running = sink();
        let other = sink();
        let cases = [
            (complete_request(), &running, true),
            (complete_request(), &other, false),
            (InferenceRequest::Unload, &running, false),
        ];

        let newer = cases
            .clone()
            .map(|(request, waiting_sink, _)| has_newer_completion(request, waiting_sink, &running));

        assert_eq!(newer, cases.map(|(_, _, is_newer)| is_newer));
    }

    #[test]
    fn only_a_waiting_load_or_unload_changes_the_model() {
        let cases = [
            (vec![load_request()], true),
            (vec![InferenceRequest::Unload], true),
            (vec![complete_request(), InferenceRequest::Unload], true),
            (vec![gpu_memory_request(), load_request()], true),
            (vec![complete_request()], false),
            (vec![gpu_memory_request()], false),
            (vec![], false),
        ];

        let changes = cases
            .clone()
            .map(|(waiting, _)| has_waiting_model_change(waiting));

        assert_eq!(changes, cases.map(|(_, is_change)| is_change));
    }

    #[test]
    fn jobs_keep_their_order_after_a_look_for_a_model_change() {
        let jobs = queue_of(vec![
            complete_request(),
            gpu_memory_request(),
            InferenceRequest::Unload,
        ]);
        let mut queue = JobQueue::new(&jobs);
        queue.has_waiting_model_change();

        let order = [queue.next(), queue.next(), queue.next()].map(|job| job.map(|job| job.request));

        assert_eq!(
            order,
            [
                Some(complete_request()),
                Some(gpu_memory_request()),
                Some(InferenceRequest::Unload),
            ]
        );
    }

    fn is_unload_next_after_giving_back(request: InferenceRequest) -> bool {
        let jobs = queue_of(vec![]);
        let mut queue = JobQueue::new(&jobs);
        queue.give_back(Job::new(request, sink()));
        queue.is_unload_next()
    }

    #[test]
    fn only_an_unload_that_was_given_back_unloads_next() {
        let requests = [InferenceRequest::Unload, load_request()];

        let unloads = requests.map(is_unload_next_after_giving_back);

        assert_eq!(unloads, [true, false]);
    }

    #[test]
    fn empty_queue_does_not_unload_next() {
        let jobs = queue_of(vec![]);

        let unloads = JobQueue::new(&jobs).is_unload_next();

        assert!(!unloads);
    }

    #[test]
    fn empty_queue_has_no_newer_completion() {
        let (_sender, jobs) = mpsc::channel();

        let is_newer = JobQueue::new(&jobs).has_newer_completion(&sink());

        assert!(!is_newer);
    }

    #[test]
    fn job_that_was_looked_at_comes_next() {
        let (sender, jobs) = mpsc::channel();
        sender
            .send(Job::new(complete_request(), sink()))
            .expect("the queue receives jobs");
        let mut queue = JobQueue::new(&jobs);
        queue.has_newer_completion(&sink());

        let next = queue.next().map(|job| job.request);

        assert_eq!(next, Some(complete_request()));
    }

    #[test]
    fn any_job_in_the_queue_waits() {
        let (sender, jobs) = mpsc::channel();
        sender
            .send(Job::new(InferenceRequest::Unload, sink()))
            .expect("the queue receives jobs");

        let waits = JobQueue::new(&jobs).has_waiting_job();

        assert!(waits);
    }

    #[test]
    fn job_in_the_queue_comes_within_the_limit() {
        let (sender, jobs) = mpsc::channel();
        sender
            .send(Job::new(complete_request(), sink()))
            .expect("the queue receives jobs");

        let waited = JobQueue::new(&jobs).next_within(Duration::ZERO);

        assert!(matches!(
            waited,
            Waited::Job(Job {
                request: InferenceRequest::Complete { .. },
                ..
            })
        ));
    }

    #[test]
    fn job_that_was_looked_at_comes_within_the_limit() {
        let (sender, jobs) = mpsc::channel();
        sender
            .send(Job::new(InferenceRequest::Unload, sink()))
            .expect("the queue receives jobs");
        let mut queue = JobQueue::new(&jobs);
        queue.has_waiting_job();

        let waited = queue.next_within(Duration::ZERO);

        assert!(matches!(
            waited,
            Waited::Job(Job {
                request: InferenceRequest::Unload,
                ..
            })
        ));
    }

    #[test]
    fn empty_queue_is_idle_after_the_limit() {
        let (_sender, jobs) = mpsc::channel();

        let waited = JobQueue::new(&jobs).next_within(Duration::ZERO);

        assert!(matches!(waited, Waited::Idle));
    }

    #[test]
    fn queue_without_senders_is_closed() {
        let (sender, jobs) = mpsc::channel::<Job>();
        drop(sender);

        let waited = JobQueue::new(&jobs).next_within(Duration::ZERO);

        assert!(matches!(waited, Waited::Closed));
    }

    #[test]
    fn empty_queue_has_no_waiting_job() {
        let (_sender, jobs) = mpsc::channel();

        let waits = JobQueue::new(&jobs).has_waiting_job();

        assert!(!waits);
    }

    #[test]
    fn waiting_job_comes_next() {
        let (sender, jobs) = mpsc::channel();
        sender
            .send(Job::new(complete_request(), sink()))
            .expect("the queue receives jobs");
        let mut queue = JobQueue::new(&jobs);
        queue.has_waiting_job();

        let next = queue.next().map(|job| job.request);

        assert_eq!(next, Some(complete_request()));
    }
}
