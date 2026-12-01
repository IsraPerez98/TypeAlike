//! The timelines of the practice of Tab: when each letter of the field changes, when the idle hint
//! plays, and when the key cap goes up again. They are pure functions of the time, so the tests
//! need no clock.

use std::f64::consts::FRAC_PI_2;
use std::time::Duration;

use typealike_core::desktop::GHOST_TEXT_ALPHA;

use crate::settings::setup::motion::EASE_OUT_POINTS;

/// The time between the starts of two letters of the suggestion when it arrives.
const REVEAL_LETTER_GAP: Duration = Duration::from_millis(14);
/// The fade of one letter of the suggestion when it arrives.
const REVEAL_LETTER_FADE: Duration = Duration::from_millis(140);
/// The pass of the bright band over the suggestion.
pub(super) const SHIMMER_TIME: Duration = Duration::from_millis(700);
/// The width of the bright band, in letters.
const SHIMMER_BAND_LETTERS: f64 = 5.0;
/// The opacity of a letter of the suggestion in the middle of the bright band.
const SHIMMER_PEAK: f64 = 0.85;
/// The time between the starts of two letters of the accent wave.
const WAVE_LETTER_GAP: Duration = Duration::from_millis(18);
/// The wait from the last Tab to the first letter of the accent wave.
const WAVE_START: Duration = Duration::from_millis(80);
const WAVE_UP: Duration = Duration::from_millis(120);
const WAVE_DOWN: Duration = Duration::from_millis(360);
/// The first idle hint after this long without a key, and the second one.
const IDLE_HINT_WAITS: [Duration; 2] = [Duration::from_secs(4), Duration::from_secs(14)];
/// The key cap stays down at least this long, so that a quick press shows.
const MIN_KEY_PRESS: Duration = Duration::from_millis(90);
/// The key cap goes up after this long without a key up, such as when the window loses the
/// focus while the key is down.
const KEY_PRESS_TIMEOUT: Duration = Duration::from_millis(400);
/// The ease-in curve of the system, for the parts that leave.
const EASE_IN_POINTS: [f32; 4] = [0.42, 0.0, 1.0, 1.0];
const CURVE_STEPS: u32 = 32;

/// The opacity of a letter of the suggestion, as the overlay of the suggestions shows it.
pub(super) fn ghost_opacity() -> f64 {
    f64::from(GHOST_TEXT_ALPHA) / f64::from(u8::MAX)
}

/// How far the `letter` of the suggestion arrived `elapsed` after the start of its arrival, from
/// 0 to 1. The letters arrive from the left.
pub(super) fn ghost_reveal_fraction(letter: usize, elapsed: Duration) -> f64 {
    step_fraction(letter, elapsed, REVEAL_LETTER_GAP, REVEAL_LETTER_FADE)
}

/// How long the arrival of a suggestion of `letters` letters takes.
pub(super) fn reveal_time(letters: usize) -> Duration {
    steps_time(letters, REVEAL_LETTER_GAP, REVEAL_LETTER_FADE)
}

/// The fraction from 0 to 1 that `letter` reached `elapsed` after the start of a change whose
/// letters start `gap` apart and each take `fade`, on the ease-out curve.
pub(super) fn step_fraction(letter: usize, elapsed: Duration, gap: Duration, fade: Duration) -> f64 {
    let start = gap.saturating_mul(u32::try_from(letter).unwrap_or(u32::MAX));
    ease_out(progress(elapsed.saturating_sub(start), fade))
}

/// How long a change of `letters` letters takes when they start `gap` apart and each takes
/// `fade`.
pub(super) fn steps_time(letters: usize, gap: Duration, fade: Duration) -> Duration {
    let last = u32::try_from(letters.saturating_sub(1)).unwrap_or(u32::MAX);
    gap.saturating_mul(last).saturating_add(fade)
}

/// The opacity of the `letter` of a suggestion of `letters` letters `elapsed` after the start of
/// the pass of the bright band. Outside the band, and after the pass, it is the opacity of a
/// suggestion.
pub(super) fn shimmer_opacity(letter: usize, letters: usize, elapsed: Duration) -> f64 {
    let ghost = ghost_opacity();
    if elapsed >= SHIMMER_TIME {
        return ghost;
    }
    let travel = count(letters) + SHIMMER_BAND_LETTERS * 2.0;
    let center = progress(elapsed, SHIMMER_TIME).mul_add(travel, -SHIMMER_BAND_LETTERS);
    let half_band = SHIMMER_BAND_LETTERS / 2.0;
    let distance = ((count(letter) + 0.5) - center).abs();
    let bump = if distance < half_band {
        (FRAC_PI_2 * distance / half_band).cos().powi(2)
    } else {
        0.0
    };
    (SHIMMER_PEAK - ghost).mul_add(bump, ghost)
}

/// How far the `letter` of the finished suggestion goes to the accent color `elapsed` after the
/// last Tab, from 0 to 1. Each letter goes up and comes back, and the wave ends at 0.
pub(super) fn wave_fraction(letter: usize, elapsed: Duration) -> f64 {
    let start =
        WAVE_START.saturating_add(WAVE_LETTER_GAP.saturating_mul(u32::try_from(letter).unwrap_or(u32::MAX)));
    let Some(local) = elapsed.checked_sub(start) else {
        return 0.0;
    };
    if local < WAVE_UP {
        return ease_out(progress(local, WAVE_UP));
    }
    1.0 - ease_out(progress(local.saturating_sub(WAVE_UP), WAVE_DOWN))
}

/// How long the accent wave over `letters` letters takes.
pub(super) fn wave_time(letters: usize) -> Duration {
    WAVE_START.saturating_add(steps_time(
        letters,
        WAVE_LETTER_GAP,
        WAVE_UP.saturating_add(WAVE_DOWN),
    ))
}

/// The time without a key after which the idle hint plays when it `played` before in this
/// showing, or `None` when it played twice.
pub(super) fn idle_hint_wait(played: usize) -> Option<Duration> {
    IDLE_HINT_WAITS.get(played).copied()
}

/// Whether the idle hint plays now, `since_key` after the last key, the last click or the arrival
/// of the suggestion, when it `played` before in this showing.
pub(super) fn idle_hint_due(since_key: Duration, played: usize) -> bool {
    idle_hint_wait(played).is_some_and(|wait| since_key >= wait)
}

/// How long the key cap stays down after the key up, when the key went down `pressed_for` ago.
pub(super) fn key_release_delay(pressed_for: Duration) -> Duration {
    MIN_KEY_PRESS.saturating_sub(pressed_for)
}

/// The time after a key down when the key cap goes up without a key up.
pub(super) const fn key_press_timeout() -> Duration {
    KEY_PRESS_TIMEOUT
}

/// Whether the key cap goes up without a key up, when the key went down `pressed_for` ago.
pub(super) fn is_key_release_due(pressed_for: Duration) -> bool {
    pressed_for >= KEY_PRESS_TIMEOUT
}

/// The share of `total` that `elapsed` is, from 0 to 1.
pub(super) fn progress(elapsed: Duration, total: Duration) -> f64 {
    if total.is_zero() {
        return 1.0;
    }
    (elapsed.as_secs_f64() / total.as_secs_f64()).clamp(0.0, 1.0)
}

/// The ease-out curve of the welcome step at `progress`, from 0 to 1.
pub(super) fn ease_out(progress: f64) -> f64 {
    cubic_bezier(EASE_OUT_POINTS, progress)
}

/// The ease-in curve of the system at `progress`, from 0 to 1.
pub(super) fn ease_in(progress: f64) -> f64 {
    cubic_bezier(EASE_IN_POINTS, progress)
}

/// The value of the cubic Bézier timing curve with the control `points` at the time `progress`,
/// as Core Animation computes it.
fn cubic_bezier(points: [f32; 4], progress: f64) -> f64 {
    let [first_x, first_y, second_x, second_y] = points.map(f64::from);
    let along = |first: f64, second: f64, time: f64| {
        let rest = 1.0 - time;
        3.0 * rest * rest * time * first + 3.0 * rest * time * time * second + time * time * time
    };
    let target = progress.clamp(0.0, 1.0);
    let (mut low, mut high) = (0.0, 1.0);
    for _ in 0..CURVE_STEPS {
        let middle = f64::midpoint(low, high);
        if along(first_x, second_x, middle) < target {
            low = middle;
        } else {
            high = middle;
        }
    }
    along(first_y, second_y, f64::midpoint(low, high))
}

fn count(letters: usize) -> f64 {
    f64::from(u32::try_from(letters).unwrap_or(u32::MAX))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::setup::motion::intro_suggestion_start;

    const LONGEST_TYPED_WORD: usize = 3;
    const LONGEST_SUGGESTION: usize = 30;

    #[test]
    fn suggestion_starts_by_1_s_and_shows_by_1_5_s() {
        let start = intro_suggestion_start(LONGEST_TYPED_WORD);

        let shown = start + reveal_time(LONGEST_SUGGESTION);

        assert!(start <= Duration::from_secs(1) && shown <= Duration::from_millis(1500));
    }

    #[test]
    fn ghost_reveal_goes_from_left_to_right() {
        let fractions = [0, 5, 20].map(|letter| ghost_reveal_fraction(letter, Duration::from_millis(100)));

        assert!(fractions[0] > fractions[1] && fractions[1] > fractions[2]);
    }

    #[test]
    fn ghost_reveal_ends_with_each_letter_shown() {
        let fractions = [0, 23].map(|letter| ghost_reveal_fraction(letter, reveal_time(24)));

        assert!(fractions.iter().all(|&fraction| (fraction - 1.0).abs() < 1e-9));
    }

    #[test]
    fn shimmer_passes_once() {
        let during = shimmer_opacity(10, 20, SHIMMER_TIME / 2);
        let after = shimmer_opacity(10, 20, SHIMMER_TIME);

        assert!(during > ghost_opacity() && (after - ghost_opacity()).abs() < 1e-9);
    }

    #[test]
    fn shimmer_band_moves_from_left_to_right() {
        let early = [0, 19].map(|letter| shimmer_opacity(letter, 20, SHIMMER_TIME / 5));

        assert!(early[0] > early[1]);
    }

    #[test]
    fn shimmer_never_goes_past_its_peak() {
        let peak = shimmer_opacity(10, 20, SHIMMER_TIME / 2);

        assert!(peak <= SHIMMER_PEAK + 1e-9);
    }

    #[test]
    fn word_wave_ends_with_the_text_color() {
        let fractions = [0, 19].map(|letter| wave_fraction(letter, wave_time(20)));

        assert!(fractions.iter().all(|&fraction| fraction.abs() < 1e-9));
    }

    #[test]
    fn word_wave_reaches_the_accent_color_at_each_letter() {
        let peak = wave_fraction(3, WAVE_START + WAVE_LETTER_GAP * 3 + WAVE_UP);

        assert!((peak - 1.0).abs() < 1e-9);
    }

    #[test]
    fn word_wave_waits_before_its_first_letter() {
        assert!(wave_fraction(0, WAVE_START).abs() < 1e-9);
    }

    #[test]
    fn idle_hint_waits_4_s_after_the_last_key() {
        let due = [Duration::from_millis(3999), Duration::from_secs(4)].map(|since| idle_hint_due(since, 0));

        assert_eq!(due, [false, true]);
    }

    #[test]
    fn idle_hint_plays_at_most_twice() {
        let due = [(13, 1), (14, 1), (60, 2)]
            .map(|(seconds, played)| idle_hint_due(Duration::from_secs(seconds), played));

        assert_eq!(due, [false, true, false]);
    }

    #[test]
    fn key_cap_stays_down_at_least_90_ms() {
        let delays = [30, 90, 200].map(|pressed| key_release_delay(Duration::from_millis(pressed)));

        assert_eq!(delays, [60, 0, 0].map(Duration::from_millis));
    }

    #[test]
    fn key_cap_releases_after_400_ms_without_a_key_up() {
        let due = [399, 400].map(|pressed| is_key_release_due(Duration::from_millis(pressed)));

        assert_eq!(due, [false, true]);
    }

    #[test]
    fn ease_out_goes_from_zero_to_one_and_starts_fast() {
        let values = [0.0, 0.5, 1.0].map(ease_out);

        assert!(values[0].abs() < 1e-6 && values[1] > 0.75 && (values[2] - 1.0).abs() < 1e-6);
    }

    #[test]
    fn ease_in_starts_slow() {
        assert!(ease_in(0.5) < 0.5);
    }

    #[test]
    fn ghost_opacity_is_the_opacity_of_the_overlay() {
        assert!((ghost_opacity() - 128.0 / 255.0).abs() < 1e-9);
    }
}
