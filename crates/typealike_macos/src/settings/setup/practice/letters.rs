//! The letters of the practice field: how each one looks at a time, from the effects that run on
//! it. A letter rests in one of three looks: typed text, the gray suggestion, or hidden. An effect
//! moves some letters between looks over a time, and the letters rest in their look after it.

use std::ops::Range;
use std::time::{Duration, Instant};

use crate::settings::setup::motion::TYPING_LETTER_TIME;
use crate::settings::setup::practice::timeline::{
    SHIMMER_TIME, ease_in, ease_out, ghost_opacity, ghost_reveal_fraction, progress, reveal_time,
    shimmer_opacity, step_fraction, steps_time, wave_fraction, wave_time,
};

/// How a letter of the field looks: its opacity, and how far its color goes from the text color
/// to the accent color, both from 0 to 1.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct LetterLook {
    pub(super) opacity: f64,
    pub(super) accent: f64,
}

impl LetterLook {
    const TYPED: Self = Self {
        opacity: 1.0,
        accent: 0.0,
    };
    const HIDDEN: Self = Self {
        opacity: 0.0,
        accent: 0.0,
    };

    fn ghost() -> Self {
        Self {
            opacity: ghost_opacity(),
            accent: 0.0,
        }
    }
}

/// What follows the typed text in the field.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Tail {
    /// The gray suggestion, or nothing.
    Suggestion,
    /// Letters that fade out, such as a suggestion that hides.
    Fading,
}

/// A change of some letters of the field over time.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum LetterEffect {
    /// The letters type themselves one after the other.
    Typing,
    /// The letters of the suggestion arrive one after the other from the left.
    Reveal,
    /// The letters fade in together over the time.
    FadeIn(Duration),
    /// The letters fade out together from the opacity `from` over the `time`.
    FadeOut { from: f64, time: Duration },
    /// A bright band passes over the letters of the suggestion once.
    Shimmer,
    /// The letters go from the opacity `from` to the text color one after the other, `gap` apart,
    /// each over `fade`.
    Accept {
        from: f64,
        gap: Duration,
        fade: Duration,
    },
    /// The letters go to the accent color and back, one after the other.
    Wave,
}

impl LetterEffect {
    /// How long the effect takes on `letters` letters.
    fn time(self, letters: usize) -> Duration {
        match self {
            Self::Typing => TYPING_LETTER_TIME.saturating_mul(u32::try_from(letters).unwrap_or(u32::MAX)),
            Self::Reveal => reveal_time(letters),
            Self::FadeIn(time) | Self::FadeOut { time, .. } => time,
            Self::Shimmer => SHIMMER_TIME,
            Self::Accept { gap, fade, .. } => steps_time(letters, gap, fade),
            Self::Wave => wave_time(letters),
        }
    }

    /// Whether the effect belongs to the arrival of the suggestion, which a key or a click ends at
    /// once.
    pub(super) fn is_entrance(self) -> bool {
        matches!(
            self,
            Self::Typing | Self::Reveal | Self::FadeIn(_) | Self::Shimmer
        )
    }

    /// Whether the effect stays after a key changes the field: only the effects on typed text.
    pub(super) fn outlives_a_key(self) -> bool {
        matches!(self, Self::Accept { .. } | Self::Wave)
    }

    /// Whether the effect changes a letter of `part`. A fading tail and the suggestion after it
    /// take the same places, so each effect changes only the letters of its own part.
    fn changes(self, part: LetterPart) -> bool {
        let own_part = match self {
            Self::Typing | Self::Accept { .. } | Self::Wave => LetterPart::Typed,
            Self::Reveal | Self::FadeIn(_) | Self::Shimmer => LetterPart::Suggestion,
            Self::FadeOut { .. } => LetterPart::Fading,
        };
        own_part == part
    }
}

/// What a letter of the field is part of.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum LetterPart {
    Typed,
    Suggestion,
    Fading,
}

/// An effect on the `letters` of the field, which starts at `start`. Before its start, its
/// letters show its first frame.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct ScheduledEffect {
    pub(super) effect: LetterEffect,
    pub(super) letters: Range<usize>,
    pub(super) start: Instant,
}

impl ScheduledEffect {
    /// How many letters a typing effect shows at `now`: none before its start, then one more at
    /// each interval.
    fn typed_letters(&self, now: Instant) -> usize {
        now.checked_duration_since(self.start).map_or(0, |elapsed| {
            usize::try_from(elapsed.as_nanos() / TYPING_LETTER_TIME.as_nanos())
                .unwrap_or(usize::MAX)
                .saturating_add(1)
        })
    }

    /// When the effect ends.
    pub(super) fn end(&self) -> Instant {
        self.start + self.effect.time(self.letters.len())
    }

    /// The look of the letter at `index` at `now`, from its look `look` before this effect.
    fn apply(&self, index: usize, now: Instant, look: LetterLook) -> LetterLook {
        let Some(letter) = index
            .checked_sub(self.letters.start)
            .filter(|_| self.letters.contains(&index))
        else {
            return look;
        };
        let elapsed = now.saturating_duration_since(self.start);
        match self.effect {
            LetterEffect::Typing if letter >= self.typed_letters(now) => LetterLook::HIDDEN,
            LetterEffect::Typing => look,
            LetterEffect::Reveal => LetterLook {
                opacity: look.opacity * ghost_reveal_fraction(letter, elapsed),
                ..look
            },
            LetterEffect::FadeIn(time) => LetterLook {
                opacity: look.opacity * ease_out(progress(elapsed, time)),
                ..look
            },
            LetterEffect::FadeOut { from, time } => LetterLook {
                opacity: from * (1.0 - ease_in(progress(elapsed, time))),
                ..look
            },
            LetterEffect::Shimmer => LetterLook {
                opacity: look.opacity * shimmer_opacity(letter, self.letters.len(), elapsed)
                    / ghost_opacity(),
                ..look
            },
            LetterEffect::Accept { from, gap, fade } => LetterLook {
                opacity: (look.opacity - from).mul_add(step_fraction(letter, elapsed, gap, fade), from),
                ..look
            },
            LetterEffect::Wave => LetterLook {
                accent: wave_fraction(letter, elapsed),
                ..look
            },
        }
    }
}

/// The look of each of the `count` letters of the field at `now`. The first `typed` letters are
/// typed text, and the letters after them are the `tail`. Each effect that runs at `now` changes
/// its letters.
pub(super) fn letter_looks(
    count: usize,
    typed: usize,
    tail: Tail,
    effects: &[ScheduledEffect],
    now: Instant,
) -> Vec<LetterLook> {
    let running: Vec<&ScheduledEffect> = effects.iter().filter(|effect| now < effect.end()).collect();
    (0..count)
        .map(|index| {
            let (part, rest) = match tail {
                _ if index < typed => (LetterPart::Typed, LetterLook::TYPED),
                Tail::Suggestion => (LetterPart::Suggestion, LetterLook::ghost()),
                Tail::Fading => (LetterPart::Fading, LetterLook::HIDDEN),
            };
            running
                .iter()
                .filter(|effect| effect.effect.changes(part))
                .fold(rest, |look, effect| effect.apply(index, now, look))
        })
        .collect()
}

/// How many letters at the end of the typed text a typing effect still hides at `now`, so that
/// the caret stays after the last typed letter.
pub(super) fn letters_left_to_type(effects: &[ScheduledEffect], now: Instant) -> usize {
    effects
        .iter()
        .filter(|effect| effect.effect == LetterEffect::Typing && now < effect.end())
        .map(|effect| effect.letters.len().saturating_sub(effect.typed_letters(now)))
        .sum()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scheduled(effect: LetterEffect, letters: Range<usize>, start: Instant) -> ScheduledEffect {
        ScheduledEffect {
            effect,
            letters,
            start,
        }
    }

    #[test]
    fn letters_rest_as_typed_text_then_the_suggestion() {
        let looks = letter_looks(3, 1, Tail::Suggestion, &[], Instant::now());

        assert_eq!(
            looks,
            vec![LetterLook::TYPED, LetterLook::ghost(), LetterLook::ghost()]
        );
    }

    #[test]
    fn fading_tail_rests_hidden() {
        let looks = letter_looks(2, 1, Tail::Fading, &[], Instant::now());

        assert_eq!(looks, vec![LetterLook::TYPED, LetterLook::HIDDEN]);
    }

    #[test]
    fn effect_shows_its_first_frame_before_its_start() {
        let now = Instant::now();
        let reveal = scheduled(LetterEffect::Reveal, 0..2, now + Duration::from_secs(1));

        let looks = letter_looks(2, 0, Tail::Suggestion, &[reveal], now);

        assert!(looks.iter().all(|look| look.opacity.abs() < 1e-9));
    }

    #[test]
    fn accepted_word_ends_in_the_text_color() {
        let start = Instant::now();
        let accept = scheduled(
            LetterEffect::Accept {
                from: ghost_opacity(),
                gap: Duration::from_millis(20),
                fade: Duration::from_millis(120),
            },
            0..4,
            start,
        );
        let end = accept.end();

        let looks = letter_looks(4, 4, Tail::Suggestion, &[accept], end);

        assert_eq!(looks, vec![LetterLook::TYPED; 4]);
    }

    #[test]
    fn accepted_word_starts_gray() {
        let start = Instant::now();
        let accept = scheduled(
            LetterEffect::Accept {
                from: ghost_opacity(),
                gap: Duration::from_millis(20),
                fade: Duration::from_millis(120),
            },
            0..4,
            start,
        );

        let looks = letter_looks(4, 4, Tail::Suggestion, &[accept], start);

        assert!((looks[3].opacity - ghost_opacity()).abs() < 1e-9);
    }

    #[test]
    fn fading_letters_start_at_their_opacity() {
        let start = Instant::now();
        let fade = scheduled(
            LetterEffect::FadeOut {
                from: 1.0,
                time: Duration::from_millis(160),
            },
            1..2,
            start,
        );

        let looks = letter_looks(2, 1, Tail::Fading, &[fade], start);

        assert_eq!(looks[1], LetterLook::TYPED);
    }

    #[test]
    fn typing_hides_each_letter_until_its_turn() {
        let start = Instant::now();
        let typing = scheduled(LetterEffect::Typing, 1..4, start);

        let looks = letter_looks(4, 4, Tail::Suggestion, &[typing], start + TYPING_LETTER_TIME);

        assert_eq!(
            looks.iter().map(|look| look.opacity).collect::<Vec<_>>(),
            vec![1.0, 1.0, 1.0, 0.0]
        );
    }

    #[test]
    fn typing_hides_each_letter_before_its_start() {
        let now = Instant::now();
        let typing = scheduled(LetterEffect::Typing, 1..4, now + Duration::from_secs(1));

        let looks = letter_looks(4, 4, Tail::Suggestion, std::slice::from_ref(&typing), now);

        assert_eq!(
            (
                looks.iter().map(|look| look.opacity).collect::<Vec<_>>(),
                letters_left_to_type(&[typing], now)
            ),
            (vec![1.0, 0.0, 0.0, 0.0], 3)
        );
    }

    #[test]
    fn suggestion_waits_while_the_letters_before_it_fade_out() {
        let now = Instant::now();
        let effects = [
            scheduled(
                LetterEffect::FadeOut {
                    from: 1.0,
                    time: Duration::from_millis(160),
                },
                1..3,
                now,
            ),
            scheduled(LetterEffect::Reveal, 1..3, now + Duration::from_millis(200)),
        ];

        let looks = letter_looks(3, 1, Tail::Fading, &effects, now);

        assert_eq!(looks[1], LetterLook::TYPED);
    }

    #[test]
    fn caret_waits_after_the_last_typed_letter() {
        let start = Instant::now();
        let typing = [scheduled(LetterEffect::Typing, 1..4, start)];

        let left = [Duration::ZERO, TYPING_LETTER_TIME * 2, TYPING_LETTER_TIME * 3]
            .map(|elapsed| letters_left_to_type(&typing, start + elapsed));

        assert_eq!(left, [2, 0, 0]);
    }

    #[test]
    fn wave_leaves_the_opacity() {
        let start = Instant::now();
        let wave = scheduled(LetterEffect::Wave, 0..1, start);

        let looks = letter_looks(
            1,
            1,
            Tail::Suggestion,
            &[wave],
            start + Duration::from_millis(200),
        );

        assert!((looks[0].opacity - 1.0).abs() < 1e-9 && looks[0].accent > 0.0);
    }
}
