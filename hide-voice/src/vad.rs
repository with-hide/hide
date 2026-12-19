//! Where speech pauses: a small energy detector that splits a 16 kHz mono
//! stream into phrases and hears when the person stopped talking.
//!
//! Each 20 ms frame is speech when its level stands [`OVER_FLOOR`] times
//! above the room's floor, the quietest frame of the last two seconds, and
//! above [`MIN_LEVEL`]. A floor that follows the quietest recent frame keeps
//! up with a fan or a busy room without a model; whisper.cpp's own detector
//! needs a second model file and reads a whole recording at once.

use std::collections::VecDeque;

/// Samples per second of the stream.
pub const RATE: usize = 16_000;
const FRAME: usize = RATE / 50;
const fn frames(ms: usize) -> usize {
    ms / 20
}

/// The pause that ends a phrase: its text follows about this much after the
/// person paused, plus the time to transcribe it. Long enough to keep
/// intra-word stop closures (20–60 ms) and short 300 ms hesitations intact.
pub const PHRASE_PAUSE_MS: usize = 360;
/// The silence after speech that ends an utterance, which talk mode sends
/// on. Longer than a phrase's pause, so a breath between phrases is not one.
pub const UTTERANCE_PAUSE_MS: usize = 1_200;
/// The longest phrase: past it the phrase is cut even while the person goes
/// on, inside Whisper's 30-second window.
pub const MAX_PHRASE_MS: usize = 25_000;
/// The least speech a phrase needs; a click or a cough shorter than this is
/// no phrase.
const MIN_SPEECH_MS: usize = 160;
/// What is kept before the frame that started a phrase, so its first sound
/// is not clipped.
const PRE_ROLL_MS: usize = 300;
/// The silence kept at a phrase's end.
const TAIL_MS: usize = 200;
/// How far back the floor looks.
const FLOOR_WINDOW_MS: usize = 2_000;
/// The floor assumed until that window has filled: a quiet room's.
const START_FLOOR: f32 = 0.002;
/// How far above the floor speech stands (about 10 dB).
const OVER_FLOOR: f32 = 3.0;
/// The quietest level that is ever speech, so a silent line's dither is not.
const MIN_LEVEL: f32 = 0.006;

/// What the detector heard in the samples it was given.
#[derive(Debug, PartialEq)]
pub enum Heard {
    /// A finished phrase.
    Phrase(Phrase),
    /// The person has been quiet for [`UTTERANCE_PAUSE_MS`] after speech.
    UtteranceEnd,
}

/// A phrase's samples, from just before its first sound to a little after
/// its last, and where the first of them stands in the recording, counted
/// in samples from its start: what says when it was said, however late its
/// text is written.
#[derive(Debug, PartialEq)]
pub struct Phrase {
    pub samples: Vec<i16>,
    pub start: usize,
}

/// The detector's state across the chunks of one recording.
#[derive(Debug)]
pub struct Segmenter {
    partial: Vec<i16>,
    /// The samples taken in whole frames so far.
    seen: usize,
    /// Where the phrase under way starts in the recording.
    start: usize,
    levels: VecDeque<f32>,
    pre: VecDeque<i16>,
    phrase: Vec<i16>,
    in_phrase: bool,
    speech_frames: usize,
    silent_frames: usize,
    /// Quiet frames since the last phrase ended, while an utterance is open.
    quiet_frames: usize,
    utterance_open: bool,
}

impl Default for Segmenter {
    fn default() -> Self {
        Self {
            partial: Vec::with_capacity(FRAME),
            seen: 0,
            start: 0,
            levels: VecDeque::with_capacity(frames(FLOOR_WINDOW_MS)),
            pre: VecDeque::with_capacity(PRE_ROLL_MS * RATE / 1000),
            phrase: Vec::new(),
            in_phrase: false,
            speech_frames: 0,
            silent_frames: 0,
            quiet_frames: 0,
            utterance_open: false,
        }
    }
}

impl Segmenter {
    /// Takes the next samples and says what ended in them.
    pub fn feed(&mut self, samples: &[i16]) -> Vec<Heard> {
        let mut heard = Vec::new();
        let mut rest = samples;
        while !rest.is_empty() {
            let take = (FRAME - self.partial.len()).min(rest.len());
            self.partial.extend_from_slice(&rest[..take]);
            rest = &rest[take..];
            if self.partial.len() == FRAME {
                let frame = std::mem::take(&mut self.partial);
                self.frame(&frame, &mut heard);
                self.partial = frame;
                self.partial.clear();
            }
        }
        heard
    }

    /// Ends the recording: the phrase under way, if it holds speech, with
    /// the samples not yet a whole frame.
    pub fn finish(mut self) -> Option<Phrase> {
        if !self.in_phrase {
            return None;
        }
        self.phrase.extend_from_slice(&self.partial);
        (self.speech_frames >= frames(MIN_SPEECH_MS)).then_some(Phrase {
            samples: self.phrase,
            start: self.start,
        })
    }

    fn frame(&mut self, frame: &[i16], heard: &mut Vec<Heard>) {
        // What comes before a phrase is always the samples just before this
        // frame, so a phrase starts that many samples before it.
        let at = self.seen;
        self.seen += frame.len();
        let level = level(frame);
        let speech = level > MIN_LEVEL && level > self.floor() * OVER_FLOOR;
        if self.levels.len() == frames(FLOOR_WINDOW_MS) {
            self.levels.pop_front();
        }
        self.levels.push_back(level);
        if !self.in_phrase {
            if speech {
                self.in_phrase = true;
                self.start = at - self.pre.len();
                self.phrase = self.pre.drain(..).collect();
                self.phrase.extend_from_slice(frame);
                self.speech_frames = 1;
                self.silent_frames = 0;
                return;
            }
            self.keep_before(frame);
            if self.utterance_open {
                self.quiet_frames += 1;
                if self.quiet_frames >= frames(UTTERANCE_PAUSE_MS) {
                    self.utterance_open = false;
                    heard.push(Heard::UtteranceEnd);
                }
            }
            return;
        }
        self.phrase.extend_from_slice(frame);
        if speech {
            self.speech_frames += 1;
            self.silent_frames = 0;
        } else {
            self.silent_frames += 1;
        }
        let paused = self.silent_frames >= frames(PHRASE_PAUSE_MS);
        if !paused && self.phrase.len() < MAX_PHRASE_MS * RATE / 1000 {
            return;
        }
        // The silence past the phrase's tail starts the next phrase's
        // pre-roll, as it would have had the person been quiet longer.
        let tail = frames(TAIL_MS);
        if self.silent_frames > tail {
            let cut = (self.silent_frames - tail) * FRAME;
            let after = self.phrase.split_off(self.phrase.len() - cut);
            self.keep_before(&after);
        }
        let phrase = std::mem::take(&mut self.phrase);
        self.in_phrase = false;
        if self.speech_frames >= frames(MIN_SPEECH_MS) {
            heard.push(Heard::Phrase(Phrase {
                samples: phrase,
                start: self.start,
            }));
            self.utterance_open = true;
            self.quiet_frames = self.silent_frames;
        }
        self.speech_frames = 0;
        self.silent_frames = 0;
    }

    /// Keeps `samples` as the newest of what comes before a phrase.
    fn keep_before(&mut self, samples: &[i16]) {
        self.pre.extend(samples);
        let keep = PRE_ROLL_MS * RATE / 1000;
        while self.pre.len() > keep {
            self.pre.pop_front();
        }
    }

    fn floor(&self) -> f32 {
        let quietest = self.levels.iter().copied().fold(f32::INFINITY, f32::min);
        if self.levels.len() < frames(FLOOR_WINDOW_MS) {
            quietest.min(START_FLOOR)
        } else {
            quietest
        }
    }
}

/// A frame's root-mean-square level, full scale 1.0.
fn level(frame: &[i16]) -> f32 {
    let sum: f64 = frame
        .iter()
        .map(|&sample| {
            let sample = f64::from(sample) / 32_768.0;
            sample * sample
        })
        .sum();
    (sum / frame.len() as f64).sqrt() as f32
}

#[cfg(test)]
mod tests {
    use super::*;

    use crate::sample::{hush, speech, tone, voice};

    fn feed_in_chunks(segmenter: &mut Segmenter, samples: &[i16]) -> Vec<Heard> {
        // A window sends about 100 ms at a time, never frame-aligned.
        samples
            .chunks(1_597)
            .flat_map(|chunk| segmenter.feed(chunk))
            .collect()
    }

    fn lengths(heard: &[Heard]) -> Vec<Option<usize>> {
        heard
            .iter()
            .map(|heard| match heard {
                Heard::Phrase(phrase) => Some(phrase.samples.len() * 1000 / RATE),
                Heard::UtteranceEnd => None,
            })
            .collect()
    }

    #[test]
    fn two_phrases_with_a_short_pause_are_two_phrases_and_one_utterance() {
        let mut segmenter = Segmenter::default();
        let mut audio = hush(500);
        audio.extend(speech(1_000));
        audio.extend(hush(700));
        audio.extend(speech(800));
        audio.extend(hush(1_500));
        let heard = feed_in_chunks(&mut segmenter, &audio);
        // Each phrase keeps 300 ms before it and 200 ms after it.
        assert_eq!(lengths(&heard), vec![Some(1_500), Some(1_300), None]);
    }

    #[test]
    fn each_phrase_says_where_it_starts_in_the_recording() {
        let mut segmenter = Segmenter::default();
        let mut audio = hush(500);
        audio.extend(speech(1_000));
        audio.extend(hush(2_000));
        audio.extend(speech(800));
        audio.extend(hush(700));
        let starts: Vec<usize> = feed_in_chunks(&mut segmenter, &audio)
            .iter()
            .filter_map(|heard| match heard {
                Heard::Phrase(phrase) => Some(phrase.start * 1000 / RATE),
                Heard::UtteranceEnd => None,
            })
            .collect();
        // Each from 300 ms before its first sound: 500 - 300, and
        // 500 + 1,000 + 2,000 - 300.
        assert_eq!(starts, vec![200, 3_200]);
    }

    #[test]
    fn a_pause_shorter_than_the_phrase_pause_keeps_one_phrase() {
        let mut segmenter = Segmenter::default();
        let mut audio = speech(600);
        audio.extend(hush(300));
        audio.extend(speech(600));
        audio.extend(hush(600));
        let heard = feed_in_chunks(&mut segmenter, &audio);
        assert_eq!(lengths(&heard), vec![Some(1_700)]);
    }

    #[test]
    fn a_pause_at_the_phrase_pause_cuts_the_phrase_before_half_a_second() {
        let mut segmenter = Segmenter::default();
        let mut audio = speech(600);
        // Literal 400 ms pause (< 500 ms) so reverting PHRASE_PAUSE_MS to 500 ms fails.
        audio.extend(hush(400));
        let heard = feed_in_chunks(&mut segmenter, &audio);
        // 600 ms of speech plus the 200 ms tail.
        assert_eq!(lengths(&heard), vec![Some(800)]);
    }

    #[test]
    fn the_utterance_ends_only_after_its_longer_silence() {
        let mut segmenter = Segmenter::default();
        let mut audio = speech(600);
        audio.extend(hush(1_100));
        let heard = feed_in_chunks(&mut segmenter, &audio);
        assert_eq!(lengths(&heard), vec![Some(800)]);
        let heard = feed_in_chunks(&mut segmenter, &hush(200));
        assert_eq!(heard, vec![Heard::UtteranceEnd]);
        // Silence goes on: no second end until someone speaks again.
        assert!(feed_in_chunks(&mut segmenter, &hush(3_000)).is_empty());
    }

    #[test]
    fn a_click_is_no_phrase_and_opens_no_utterance() {
        let mut segmenter = Segmenter::default();
        let mut audio = hush(400);
        audio.extend(tone(60, 0.5));
        audio.extend(hush(2_000));
        assert!(feed_in_chunks(&mut segmenter, &audio).is_empty());
    }

    #[test]
    fn a_phrase_that_never_pauses_is_cut_at_its_longest() {
        let mut segmenter = Segmenter::default();
        let heard = feed_in_chunks(&mut segmenter, &speech(MAX_PHRASE_MS + 5_000));
        assert_eq!(lengths(&heard), vec![Some(MAX_PHRASE_MS / 1000 * 1000)]);
        // The rest is the phrase under way, which the end of the recording
        // hands over.
        let rest = segmenter.finish().expect("the speech after the cut");
        assert_eq!(rest.samples.len() * 1000 / RATE, 5_000);
        assert_eq!(rest.start * 1000 / RATE, MAX_PHRASE_MS);
    }

    #[test]
    fn a_steady_noise_louder_than_a_quiet_room_becomes_the_floor() {
        let mut segmenter = Segmenter::default();
        // A fan at 0.02 reads as speech until the floor has heard it for
        // its window, then as the room; a voice well above it is speech.
        // A steady sound is the room however loud: speech always has gaps.
        let fan = tone(4_000, 0.02);
        let first = feed_in_chunks(&mut segmenter, &fan);
        assert!(
            matches!(
                first.as_slice(),
                [Heard::Phrase { .. }, Heard::UtteranceEnd]
            ),
            "{first:?}"
        );
        assert!(feed_in_chunks(&mut segmenter, &tone(4_000, 0.02)).is_empty());
        // Between its syllables the voice falls to the fan, not below it.
        let mut talk = voice(800, 0.3, 0.02);
        talk.extend(tone(800, 0.02));
        assert_eq!(
            lengths(&feed_in_chunks(&mut segmenter, &talk)),
            vec![Some(1_300)]
        );
    }

    #[test]
    fn finishing_mid_phrase_hands_over_its_samples_and_silence_hands_none() {
        let mut segmenter = Segmenter::default();
        assert!(feed_in_chunks(&mut segmenter, &speech(700)).is_empty());
        assert_eq!(
            segmenter
                .finish()
                .map(|s| (s.start, s.samples.len() * 1000 / RATE)),
            Some((0, 700))
        );
        let mut quiet = Segmenter::default();
        feed_in_chunks(&mut quiet, &hush(1_000));
        assert_eq!(quiet.finish(), None);
    }
}
