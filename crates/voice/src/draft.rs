//! What is being said, recognised while it is said. The models take a third of the time the sound lasted, so waiting
//! for the end would leave a long silence: the words already said are kept as they come, and only the last ones are left.

use std::sync::mpsc;

use anyhow::Result;

use crate::{Cancel, Words, resample::MODEL_RATE};

/// Sound being recognised. Dropped, the work stops.
pub(crate) struct Hearing {
    pub(crate) words: mpsc::Receiver<Result<Words>>,
    pub(crate) cancel: Cancel,
}
impl Drop for Hearing {
    fn drop(&mut self) {
        self.cancel.cancel();
    }
}

const fn ms(ms: usize) -> usize {
    MODEL_RATE as usize * ms / 1000
}
/// This much new sound is worth recognising before the person pauses.
const PIECE: usize = ms(2400);
/// A word this close to the end of a piece may be cut: it is recognised again with what follows.
const UNSURE: usize = ms(800);
/// Models that don't say when each word was said only keep whole stretches between pauses, and long ones: they
/// understand short ones less well.
const STRETCH: usize = ms(6000);

struct Work {
    hearing: Hearing,
    /// Where its sound ends, in the turn.
    to: usize,
    /// Up to a pause, where no word is cut.
    whole: bool,
}

pub(crate) struct Draft {
    /// Known for good, up to `from`.
    words: String,
    from: usize,
    /// Where the last piece ended.
    tried: usize,
    work: Option<Work>,
    /// What was said up to a pause, which may be the end.
    last: Option<(String, usize)>,
    /// The model says when each word was said.
    timed: bool,
}

/// `more` after `before`: a new piece begins with a capital even in the middle of a sentence.
fn join(before: &str, more: &str) -> String {
    let mut more = more.trim();
    if before.is_empty() || more.is_empty() {
        return format!("{before}{more}");
    }
    let mut before = before;
    // A word at the edge of two pieces may be in both.
    let bare = |word: &str| {
        word.trim_matches(|c: char| !c.is_alphanumeric())
            .to_lowercase()
    };
    let (first, rest) = more.split_once(' ').unwrap_or((more, ""));
    if !bare(first).is_empty() && before.rsplit(' ').next().map(bare) == Some(bare(first)) {
        before = before.rsplit_once(' ').map_or("", |(start, _)| start);
        if before.is_empty() || rest.is_empty() {
            return format!("{before} {more}").trim().to_owned();
        }
        more = more.trim_start();
    }
    // The end of a piece is taken for the end of a sentence; a small letter tells it isn't.
    if more.starts_with(char::is_lowercase) {
        before = before.strip_suffix('.').unwrap_or(before);
    }
    let mut chars = more.chars();
    let (first, second) = (chars.next(), chars.clone().next());
    match first {
        Some(first)
            if !before.ends_with(['.', '!', '?', '…'])
                && second.is_none_or(|c| !c.is_uppercase()) =>
        {
            format!("{before} {}{}", first.to_lowercase(), chars.as_str())
        }
        _ => format!("{before} {more}"),
    }
}

impl Draft {
    pub(crate) fn new(timed: bool) -> Self {
        Self {
            words: String::new(),
            from: 0,
            tried: 0,
            work: None,
            last: None,
            timed,
        }
    }
    pub(crate) fn timed(&self) -> bool {
        self.timed
    }

    fn keep(&mut self, words: &str, to: usize) {
        self.words = join(&self.words, words);
        self.from = to;
    }

    /// Takes in what was recognised since. True while something still is.
    fn poll(&mut self) -> Result<bool> {
        let Some(work) = &self.work else {
            return Ok(false);
        };
        let words = match work.hearing.words.try_recv() {
            Ok(words) => words?,
            Err(mpsc::TryRecvError::Empty) => return Ok(true),
            Err(mpsc::TryRecvError::Disconnected) => Words::default(),
        };
        let (to, whole) = (work.to, work.whole);
        self.work = None;
        if words.ends.is_empty() && !words.text.is_empty() {
            self.timed = false;
        }
        if whole {
            self.last = Some((words.text, to));
            return Ok(false);
        }
        let sure = (to - self.from).saturating_sub(UNSURE);
        let sure = (words.ends.iter())
            .take_while(|(_, end)| *end <= sure)
            .count();
        if let Some((_, end)) = words.ends[..sure].last() {
            let text: Vec<&str> = words.ends[..sure]
                .iter()
                .map(|(word, _)| word.as_str())
                .collect();
            self.keep(&text.join(" "), self.from + end);
        }
        Ok(false)
    }

    /// The person is still speaking: `sound` is the turn so far.
    pub(crate) fn go_on(
        &mut self,
        sound: &[f32],
        paused: bool,
        recognise: impl Fn(Vec<f32>) -> Hearing,
    ) -> Result<()> {
        if self.poll()? || paused {
            return Ok(());
        }
        if let Some((words, to)) = self.last.take()
            && (self.timed || to - self.from >= STRETCH)
        {
            self.keep(&words, to);
        }
        if self.timed && sound.len() - self.from >= PIECE && sound.len() - self.tried >= UNSURE {
            self.tried = sound.len();
            self.work = Some(Work {
                hearing: recognise(sound[self.from..].to_vec()),
                to: sound.len(),
                whole: false,
            });
        }
        Ok(())
    }

    /// The person paused at the end of `sound`, or finished without a pause.
    pub(crate) fn pause(&mut self, sound: &[f32], recognise: impl Fn(Vec<f32>) -> Hearing) {
        // One that ends sooner would only delay this one.
        self.work = None;
        self.last = None;
        self.work = Some(Work {
            hearing: recognise(sound[self.from..].to_vec()),
            to: sound.len(),
            whole: true,
        });
    }

    /// The person has finished: `sound` is all of the turn.
    pub(crate) fn finish(mut self, sound: &[f32], recognise: impl Fn(Vec<f32>) -> Hearing) -> Said {
        if self.last.is_none() && self.work.as_ref().is_none_or(|work| !work.whole) {
            self.pause(sound, recognise);
        }
        Said(self)
    }
}

/// A finished turn, whose last words are on the way.
pub(crate) struct Said(Draft);
impl Said {
    pub(crate) fn poll(&mut self) -> Result<Option<String>> {
        if self.0.poll()? {
            return Ok(None);
        }
        let last = self
            .0
            .last
            .take()
            .map(|(words, _)| words)
            .unwrap_or_default();
        Ok(Some(join(&self.0.words, &last)))
    }
    pub(crate) fn timed(&self) -> bool {
        self.0.timed
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use super::*;

    /// A turn of one word each half second, recognised as asked.
    struct Speech {
        turn: Vec<f32>,
        timed: bool,
        asked: RefCell<Vec<(usize, Cancel)>>,
    }
    const WORD: usize = ms(500);
    impl Speech {
        fn new(words: usize, timed: bool) -> Self {
            // Each sample says which word it is in.
            let turn = (0..words * WORD).map(|at| (at / WORD) as f32).collect();
            Self {
                turn,
                timed,
                asked: RefCell::default(),
            }
        }
        fn recognise(&self, sound: Vec<f32>) -> Hearing {
            let (tell, words) = mpsc::channel();
            let cancel = Cancel::new();
            self.asked.borrow_mut().push((sound.len(), cancel.clone()));
            let mut ends: Vec<(String, usize)> = Vec::new();
            for (at, word) in sound.iter().enumerate() {
                let word = if ends.is_empty() {
                    format!("Mot{word}")
                } else {
                    format!("mot{word}")
                };
                match ends.last_mut() {
                    Some((last, end)) if last.eq_ignore_ascii_case(&word) => *end = at + 1,
                    _ => ends.push((word, at + 1)),
                }
            }
            let text = ends
                .iter()
                .map(|(w, _)| w.as_str())
                .collect::<Vec<_>>()
                .join(" ");
            if !self.timed {
                ends.clear();
            }
            tell.send(Ok(Words { text, ends })).unwrap();
            Hearing { words, cancel }
        }
        /// Said up to `to` words, a tenth of a second at a time.
        fn say(&self, draft: &mut Draft, from: usize, to: usize) {
            for at in (from * WORD..=to * WORD).step_by(ms(100)) {
                draft
                    .go_on(&self.turn[..at], false, |sound| self.recognise(sound))
                    .unwrap();
            }
        }
        fn whole(&self) -> String {
            (0..self.turn.len() / WORD)
                .map(|n| format!("{}ot{n}", if n == 0 { "M" } else { "m" }))
                .collect::<Vec<_>>()
                .join(" ")
        }
    }

    #[test]
    fn little_is_left_to_recognise_when_a_long_turn_ends_and_every_word_is_there_once() {
        let speech = Speech::new(41, true);
        let mut draft = Draft::new(true);
        speech.say(&mut draft, 0, 41);
        draft.pause(&speech.turn, |sound| speech.recognise(sound));
        let mut said = draft.finish(&speech.turn, |_| panic!("already asked"));
        assert_eq!(said.poll().unwrap(), Some(speech.whole()));
        let asked = speech.asked.borrow();
        assert!(asked.len() > 5);
        assert!(asked.iter().all(|(length, _)| *length < PIECE + 2 * WORD));
    }

    #[test]
    fn words_known_at_a_pause_stay_when_the_person_goes_on() {
        let speech = Speech::new(8, true);
        let mut draft = Draft::new(true);
        draft.pause(&speech.turn[..3 * WORD], |sound| speech.recognise(sound));
        draft
            .go_on(&speech.turn[..3 * WORD], true, |_| panic!("paused"))
            .unwrap();
        speech.say(&mut draft, 3, 4);
        assert_eq!(
            (draft.words.as_str(), draft.from),
            ("Mot0 mot1 mot2", 3 * WORD)
        );
        let mut said = draft.finish(&speech.turn, |sound| speech.recognise(sound));
        assert_eq!(said.poll().unwrap(), Some(speech.whole()));
    }

    #[test]
    fn a_model_that_gives_no_times_keeps_long_stretches_only() {
        let speech = Speech::new(30, false);
        let mut draft = Draft::new(true);
        // The first piece tells.
        speech.say(&mut draft, 0, 6);
        assert!(!draft.timed());
        let asked = speech.asked.borrow().len();
        draft.pause(&speech.turn[..6 * WORD], |sound| speech.recognise(sound));
        speech.say(&mut draft, 6, 13);
        assert_eq!(draft.from, 0, "three seconds are recognised again");
        draft.pause(&speech.turn[..13 * WORD], |sound| speech.recognise(sound));
        speech.say(&mut draft, 13, 30);
        assert_eq!(draft.from, 13 * WORD);
        let mut said = draft.finish(&speech.turn, |sound| speech.recognise(sound));
        assert_eq!(said.poll().unwrap(), Some(speech.whole()));
        assert_eq!(speech.asked.borrow().len(), asked + 3);
    }

    #[test]
    fn pieces_make_one_sentence() {
        assert_eq!(
            join("Range le port", "Et lance les tests."),
            "Range le port et lance les tests."
        );
        assert_eq!(
            join("Range le port.", "Et lance."),
            "Range le port. Et lance."
        );
        assert_eq!(join("Mets à jour l'", "API"), "Mets à jour l' API");
        assert_eq!(
            join("Range le site.", "et lance les tests."),
            "Range le site et lance les tests."
        );
        assert_eq!(
            join("Pull request and ask", "Ask Codex."),
            "Pull request and ask Codex."
        );
        assert_eq!(join("Oui.", "Oui."), "Oui.");
        assert_eq!(join("", "Oui."), "Oui.");
        assert_eq!(join("Oui.", " "), "Oui.");
    }
}
