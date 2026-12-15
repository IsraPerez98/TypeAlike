//! Sums up the scores of the rows: how much each section raises the log probability of the next
//! word, for all apps and for each app.

use std::collections::BTreeSet;
use std::io::{self, Write};

use crate::sections::Variant;

/// The standard errors on each side of a mean in its 95% interval, from the normal distribution.
const STANDARD_ERRORS_95: f64 = 1.96;
const ALL_APPS: &str = "all";

/// The log probabilities of the next word of one row.
#[derive(Debug, Clone, PartialEq)]
pub struct ScoredRow {
    pub app: String,
    /// With the whole prompt.
    pub full: f64,
    /// With each variant that removes a section, when the prompt has that section.
    pub removed: Vec<(Variant, f64)>,
}

/// How much a section raises the log probability of the next word in a group of rows.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Gain {
    pub rows: usize,
    /// The mean of the log probability with the section less the log probability without it.
    pub mean: f64,
    /// The half width of the 95% interval of the mean, or `None` with fewer than two rows.
    pub margin: Option<f64>,
    /// The rows where the section makes the next word more likely.
    pub up: usize,
    /// The rows where the section makes the next word less likely.
    pub down: usize,
}

impl Gain {
    /// Returns the gain of the section in `rows` for `variant`, or `None` when no row has the
    /// section.
    pub fn of(rows: &[&ScoredRow], variant: Variant) -> Option<Self> {
        let gains = rows
            .iter()
            .filter_map(|row| {
                let (_, removed) = row.removed.iter().find(|(removal, _)| *removal == variant)?;
                Some(row.full - removed)
            })
            .collect::<Vec<_>>();
        let count = f64::from(u32::try_from(gains.len()).ok().filter(|&count| count > 0)?);
        let mean = gains.iter().sum::<f64>() / count;
        let margin = (gains.len() > 1).then(|| {
            let variance = gains.iter().map(|gain| (gain - mean).powi(2)).sum::<f64>() / (count - 1.0);
            STANDARD_ERRORS_95 * (variance / count).sqrt()
        });
        Some(Self {
            rows: gains.len(),
            mean,
            margin,
            up: gains.iter().filter(|&&gain| gain > 0.0).count(),
            down: gains.iter().filter(|&&gain| gain < 0.0).count(),
        })
    }
}

/// The counts of the read of the log and of the run.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Counts {
    pub key_requests: usize,
    pub bad_lines: usize,
    pub lost_prompts: usize,
    /// The rows at the start of a word with a known next word, without copies.
    pub rows_found: usize,
    /// The rows after the filter of the apps and the pick of `--max-rows`.
    pub rows_picked: usize,
    pub failed_measures: usize,
}

/// Writes the counts, then a line for each section and each group of apps: the rows, the mean
/// gain, its 95% interval, and the rows where the section raises or lowers the log probability.
///
/// # Errors
///
/// Returns the error of a write to `output`.
pub fn write_report(output: &mut impl Write, counts: &Counts, rows: &[ScoredRow]) -> io::Result<()> {
    writeln!(
        output,
        "log: {} key requests, {} bad lines, {} lost prompts",
        counts.key_requests, counts.bad_lines, counts.lost_prompts
    )?;
    writeln!(
        output,
        "rows: {} with a next word, {} picked, {} scored, {} failed measures",
        counts.rows_found,
        counts.rows_picked,
        rows.len(),
        counts.failed_measures
    )?;
    writeln!(
        output,
        "gain: log probability of the next word with the section less without it (above 0: the section helps)"
    )?;
    writeln!(
        output,
        "{:<13} {:<24} {:>5} {:>7}  {:<18} {:>5} {:>5}",
        "section", "app", "rows", "gain", "95% interval", "up", "down"
    )?;
    let apps = rows.iter().map(|row| row.app.as_str()).collect::<BTreeSet<_>>();
    for variant in Variant::REMOVALS {
        let groups = [ALL_APPS].into_iter().chain(apps.iter().copied());
        for app in groups {
            let group = rows
                .iter()
                .filter(|row| app == ALL_APPS || row.app == app)
                .collect::<Vec<_>>();
            if let Some(gain) = Gain::of(&group, variant) {
                write_gain(output, variant, app, &gain)?;
            }
        }
    }
    Ok(())
}

fn write_gain(output: &mut impl Write, variant: Variant, app: &str, gain: &Gain) -> io::Result<()> {
    let interval = gain.margin.map_or_else(String::new, |margin| {
        format!("[{:+.3}, {:+.3}]", gain.mean - margin, gain.mean + margin)
    });
    writeln!(
        output,
        "{:<13} {:<24} {:>5} {:>+7.3}  {:<18} {:>5} {:>5}",
        variant.name(),
        app,
        gain.rows,
        gain.mean,
        interval,
        gain.up,
        gain.down
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scored(app: &str, full: f64, removed: &[(Variant, f64)]) -> ScoredRow {
        ScoredRow {
            app: app.to_owned(),
            full,
            removed: removed.to_vec(),
        }
    }

    #[test]
    fn gain_is_the_mean_of_full_less_removed_with_its_95_percent_margin() {
        let rows = [
            scored("Chatter", -1.0, &[(Variant::Screen, -2.0)]),
            scored("Chatter", -1.0, &[(Variant::Screen, -4.0)]),
            scored("Chatter", -3.0, &[(Variant::Screen, -2.0)]),
            scored("Chatter", -1.0, &[(Variant::Clipboard, -9.0)]),
        ];

        let gain = Gain::of(&rows.iter().collect::<Vec<_>>(), Variant::Screen);

        let margin = 1.96 * (4.0_f64 / 3.0).sqrt();
        assert_eq!(
            gain,
            Some(Gain {
                rows: 3,
                mean: 1.0,
                margin: Some(margin),
                up: 2,
                down: 1,
            })
        );
    }

    #[test]
    fn gain_of_one_row_has_no_margin_and_of_no_row_is_none() {
        let rows = [scored("Chatter", -1.0, &[(Variant::Screen, -1.5)])];
        let group = rows.iter().collect::<Vec<_>>();

        let gains = [Variant::Screen, Variant::Examples].map(|variant| Gain::of(&group, variant));

        assert_eq!(
            gains,
            [
                Some(Gain {
                    rows: 1,
                    mean: 0.5,
                    margin: None,
                    up: 1,
                    down: 0,
                }),
                None
            ]
        );
    }

    #[test]
    fn report_gives_each_section_for_all_apps_then_for_each_app() {
        let rows = [
            scored("Inkpad", -2.0, &[(Variant::Examples, -3.0)]),
            scored(
                "Chatter",
                -1.0,
                &[(Variant::Screen, -2.0), (Variant::Examples, -1.0)],
            ),
        ];
        let counts = Counts {
            key_requests: 9,
            bad_lines: 1,
            lost_prompts: 2,
            rows_found: 3,
            rows_picked: 2,
            failed_measures: 0,
        };
        let mut output = Vec::new();

        write_report(&mut output, &counts, &rows).expect("a write to memory does not fail");

        assert_eq!(
            String::from_utf8(output).expect("the report is UTF-8"),
            "log: 9 key requests, 1 bad lines, 2 lost prompts\n\
             rows: 3 with a next word, 2 picked, 2 scored, 0 failed measures\n\
             gain: log probability of the next word with the section less without it (above 0: the section helps)\n\
             section       app                       rows    gain  95% interval          up  down\n\
             screen        all                          1  +1.000                         1     0\n\
             screen        Chatter                      1  +1.000                         1     0\n\
             examples      all                          2  +0.500  [-0.480, +1.480]       1     0\n\
             examples      Chatter                      1  +0.000                         0     0\n\
             examples      Inkpad                       1  +1.000                         1     0\n"
        );
    }
}
