//! Reads the records of a suggestion log, and rebuilds the prompt of each key request.

use std::io::{self, BufRead};

use serde::Deserialize;

const START_MESSAGE: &str = "TypeAlike started";
const FIELD_MESSAGE: &str = "read the field";
const COMPLETED_MESSAGE: &str = "completed";

/// The fields of a record that the replay reads. A record has more fields.
#[derive(Debug, Deserialize)]
struct Record {
    #[serde(default)]
    message: String,
    app_name: Option<String>,
    prompt_shared_chars: Option<usize>,
    prompt_tail: Option<String>,
    max_tokens: Option<u64>,
    /// The characters at the end of the prompt that the record holds masked.
    #[serde(default)]
    masked_chars: usize,
}

impl Record {
    /// Whether the record is of a key, and not of a preparation, and holds its whole prompt.
    fn is_key_request(&self) -> bool {
        self.masked_chars == 0 && self.max_tokens.is_some_and(|max_tokens| max_tokens > 0)
    }
}

/// A completion request of a key, with its whole prompt.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeyRequest {
    /// The line of its `completed` record in the log, from 1.
    pub id: usize,
    /// The app of the last read of the field before the request, or `None` when the log has no
    /// such read or the read had no app name.
    pub app: Option<String>,
    pub prompt: String,
}

/// The key requests of a log, and the counts of the records that the read could not use.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct LogRead {
    /// The lines that are not records, such as a line that a crash cut.
    pub bad_lines: usize,
    /// The `completed` records without a prompt, because a record before them is lost.
    pub lost_prompts: usize,
    pub requests: Vec<KeyRequest>,
}

/// Reads the records of `log`, one JSON object on each line.
///
/// Each `completed` record holds the first `prompt_shared_chars` characters of the prompt of the
/// `completed` record before it, then `prompt_tail`. A `TypeAlike started` record starts a new
/// chain of prompts. After a bad line or a record that shares more characters than the prompt
/// before it has, the prompts are lost up to the next record that shares no character. A record
/// with `masked_chars` gives no request, because its prompt lacks these typed characters. The
/// prompt of the record after it can still share its start.
///
/// # Errors
///
/// Returns the error of a read of `log`.
pub fn read_log(log: impl BufRead) -> io::Result<LogRead> {
    let mut read = LogRead::default();
    let mut previous_prompt = None;
    let mut app = None;
    for (index, line) in log.split(b'\n').enumerate() {
        let line = line?;
        if line.trim_ascii().is_empty() {
            continue;
        }
        let Ok(record) = serde_json::from_slice::<Record>(&line) else {
            read.bad_lines += 1;
            previous_prompt = None;
            continue;
        };
        match record.message.as_str() {
            START_MESSAGE => {
                previous_prompt = Some(String::new());
                app = None;
            }
            FIELD_MESSAGE => app = record.app_name,
            COMPLETED_MESSAGE => {
                previous_prompt = rebuilt_prompt(previous_prompt.as_deref(), &record);
                let Some(prompt) = &previous_prompt else {
                    read.lost_prompts += 1;
                    continue;
                };
                if record.is_key_request() {
                    read.requests.push(KeyRequest {
                        id: index + 1,
                        app: app.clone(),
                        prompt: prompt.clone(),
                    });
                }
            }
            _ => {}
        }
    }
    Ok(read)
}

/// Returns the prompt of a `completed` `record` after the prompt `previous`, or `None` when the
/// record needs characters of a prompt that is lost.
fn rebuilt_prompt(previous: Option<&str>, record: &Record) -> Option<String> {
    let shared_chars = record.prompt_shared_chars?;
    let tail = record.prompt_tail.as_deref()?;
    if shared_chars == 0 {
        return Some(tail.to_owned());
    }
    let previous = previous?;
    if previous.chars().count() < shared_chars {
        return None;
    }
    Some(previous.chars().take(shared_chars).chain(tail.chars()).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(lines: &[&str]) -> LogRead {
        read_log(lines.join("\n").as_bytes()).expect("a read from memory does not fail")
    }

    fn prompts(read: &LogRead) -> Vec<&str> {
        read.requests
            .iter()
            .map(|request| request.prompt.as_str())
            .collect()
    }

    #[test]
    fn prompt_is_the_shared_start_of_the_prompt_before_and_the_tail() {
        let log = read(&[
            r#"{"message":"TypeAlike started"}"#,
            r#"{"message":"completed","prompt_shared_chars":0,"prompt_tail":"Héllo the","max_tokens":10}"#,
            r#"{"message":"completed","prompt_shared_chars":6,"prompt_tail":"there","max_tokens":10}"#,
        ]);

        assert_eq!(prompts(&log), ["Héllo the", "Héllo there"]);
    }

    #[test]
    fn prepared_prompt_is_no_request_but_starts_the_next_prompt() {
        let log = read(&[
            r#"{"message":"completed","prompt_shared_chars":0,"prompt_tail":"Dear ","max_tokens":0}"#,
            r#"{"message":"completed","prompt_shared_chars":5,"prompt_tail":"Tom","max_tokens":10}"#,
        ]);

        assert_eq!(
            log.requests,
            [KeyRequest {
                id: 2,
                app: None,
                prompt: "Dear Tom".to_owned(),
            }]
        );
    }

    #[test]
    fn masked_prompt_is_no_request_but_starts_the_next_prompt() {
        let log = read(&[
            r#"{"message":"completed","prompt_shared_chars":0,"prompt_tail":"Shell: ••","masked_chars":2,"max_tokens":10}"#,
            r#"{"message":"completed","prompt_shared_chars":7,"prompt_tail":"map","masked_chars":0,"max_tokens":10}"#,
        ]);

        assert_eq!((prompts(&log), log.lost_prompts), (vec!["Shell: map"], 0));
    }

    #[test]
    fn request_takes_the_app_of_the_last_read_of_the_field() {
        let log = read(&[
            r#"{"message":"read the field","app_name":"Inkpad"}"#,
            r#"{"message":"read the field","app_name":"Chatter"}"#,
            r#"{"message":"completed","prompt_shared_chars":0,"prompt_tail":"Hi ","max_tokens":10}"#,
            r#"{"message":"read the field"}"#,
            r#"{"message":"completed","prompt_shared_chars":0,"prompt_tail":"Yo ","max_tokens":10}"#,
        ]);

        let apps = log
            .requests
            .iter()
            .map(|request| request.app.as_deref())
            .collect::<Vec<_>>();
        assert_eq!(apps, [Some("Chatter"), None]);
    }

    #[test]
    fn start_record_forgets_the_app_and_the_prompt_before() {
        let log = read(&[
            r#"{"message":"read the field","app_name":"Inkpad"}"#,
            r#"{"message":"completed","prompt_shared_chars":0,"prompt_tail":"Hello","max_tokens":10}"#,
            r#"{"message":"TypeAlike started"}"#,
            r#"{"message":"completed","prompt_shared_chars":3,"prompt_tail":"p","max_tokens":10}"#,
            r#"{"message":"completed","prompt_shared_chars":0,"prompt_tail":"Help","max_tokens":10}"#,
        ]);

        assert_eq!(
            (
                log.lost_prompts,
                log.requests.last().map(|request| request.app.clone())
            ),
            (1, Some(None))
        );
    }

    #[test]
    fn bad_line_loses_the_prompts_up_to_a_whole_prompt() {
        let log = read(&[
            r#"{"message":"completed","prompt_shared_chars":0,"prompt_tail":"Good morn","max_tokens":10}"#,
            r#"{"message":"completed","prompt_sha"#,
            r#"{"message":"completed","prompt_shared_chars":4,"prompt_tail":" day","max_tokens":10}"#,
            r#"{"message":"completed","prompt_shared_chars":0,"prompt_tail":"Good night","max_tokens":10}"#,
        ]);

        assert_eq!(
            (log.bad_lines, log.lost_prompts, prompts(&log)),
            (1, 1, vec!["Good morn", "Good night"])
        );
    }
}
