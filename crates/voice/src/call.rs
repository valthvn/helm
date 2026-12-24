//! A call: the microphone stays open, and each thing said comes out as words once the person has finished. Nemo is
//! paused as soon as someone speaks over them.

use std::{
    collections::VecDeque,
    path::PathBuf,
    sync::{
        Arc, Mutex, PoisonError,
        atomic::{AtomicBool, AtomicU32, Ordering},
        mpsc,
    },
    time::{Duration, Instant},
};

use anyhow::{Context, Result};

use crate::{
    BusyGuard, Cancel, Capture, Command, IN_CALL, Words,
    draft::{Draft, Hearing, Said},
    ear::{Ear, Echo, Heard, STEP},
    resample::{Flow, MODEL_RATE},
    speaking::{PLAYED, Played},
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    /// The microphone is open.
    Listening,
    /// Someone began to speak.
    Voice,
    /// They finished: their words are on the way.
    Finished,
    /// What they said; empty when it was no words.
    Words(String),
    /// The call is over.
    Failed(String),
}

#[derive(Default)]
struct Control {
    hung_up: AtomicBool,
    muted: AtomicBool,
}

trait Microphone {
    fn rate(&self) -> u32;
    fn take(&mut self) -> Vec<f32>;
    fn broken(&self) -> bool;
}
impl Microphone for Capture {
    fn rate(&self) -> u32 {
        self.rate
    }
    fn take(&mut self) -> Vec<f32> {
        Capture::take(self)
    }
    fn broken(&self) -> bool {
        self.ended()
    }
}

/// An unplugged microphone: the system may take a moment to give another one.
const TRIES: usize = 6;
const AGAIN: Duration = Duration::from_millis(500);
/// Whoever gets the words has this long to quiet Nemo before they would go on.
const HANDOVER: Duration = Duration::from_millis(200);

/// How the speakers are heard by the microphone, found in an earlier call.
static ECHO: Mutex<Echo> = Mutex::new(Echo::Unknown);

fn listen<M: Microphone>(
    control: &Control,
    echo: &Mutex<Echo>,
    played: &Played,
    mut open: impl FnMut() -> Result<M>,
    recognise: impl Fn(Vec<f32>) -> Hearing,
    tell: impl Fn(Event),
) -> Result<()> {
    let known = || *echo.lock().unwrap_or_else(PoisonError::into_inner);
    let mut microphone: Option<(M, Flow)> = None;
    let mut opened = false;
    let mut speakers: Option<Flow> = None;
    let (mut near, mut far) = (VecDeque::<f32>::new(), VecDeque::<f32>::new());
    let mut ear = Ear::new(known());
    let mut said: VecDeque<Said> = VecDeque::new();
    // A service only gives words, and each piece sent is paid for.
    let mut draft = Draft::new(!crate::cloud::listens());
    let mut go_on: Option<Instant> = None;
    // Loads the model while the person says their first words.
    let mut warm = Some(recognise(Vec::new()));
    while !control.hung_up.load(Ordering::Acquire) {
        if let Some(loaded) = &warm {
            match loaded.words.try_recv() {
                Ok(result) => {
                    result?;
                    warm = None;
                }
                Err(mpsc::TryRecvError::Empty) => {}
                Err(mpsc::TryRecvError::Disconnected) => warm = None,
            }
        }
        let muted = control.muted.load(Ordering::Acquire);
        if muted && microphone.take().is_some() {
            // What was being said is dropped with it.
            (near, far) = Default::default();
            ear = Ear::new(ear.echo());
            draft = Draft::new(draft.timed());
            go_on = Some(Instant::now());
        }
        if !muted && microphone.is_none() {
            let mut tries = if opened { TRIES } else { 1 };
            let new = loop {
                match open() {
                    Ok(new) => break new,
                    Err(error) if tries <= 1 => return Err(error),
                    Err(_) => {
                        tries -= 1;
                        std::thread::sleep(AGAIN);
                    }
                }
            };
            let flow = Flow::new(new.rate())?;
            microphone = Some((new, flow));
            opened = true;
            played.take();
            tell(Event::Listening);
        }
        if let Some((open, flow)) = &mut microphone {
            flow.push(&open.take(), &mut near)?;
            let (rate, sound) = played.take();
            if !sound.is_empty() {
                if speakers.as_ref().is_none_or(|s| s.rate() != rate) {
                    speakers = Some(Flow::new(rate)?);
                }
                if let Some(speakers) = &mut speakers {
                    speakers.push(&sound, &mut far)?;
                }
            }
            // Speakers counting faster than the microphone, all along a long call.
            let late = far.len().saturating_sub(near.len() + MODEL_RATE as usize);
            far.drain(..late);
            while near.len() >= STEP {
                let mut heard = [0.; STEP];
                let mut playing = [0.; STEP];
                (heard.iter_mut().zip(near.drain(..STEP))).for_each(|(to, s)| *to = s);
                let some = STEP.min(far.len());
                (playing.iter_mut().zip(far.drain(..some))).for_each(|(to, s)| *to = s);
                match ear.hear(&playing, &heard)? {
                    Some(Heard::Voice) => {
                        played.paused.store(true, Ordering::Release);
                        go_on = None;
                        tell(Event::Voice);
                    }
                    Some(Heard::Pause) => draft.pause(ear.so_far(), &recognise),
                    Some(Heard::Turn(sound)) => {
                        tell(Event::Finished);
                        let next = Draft::new(draft.timed());
                        said.push_back(
                            std::mem::replace(&mut draft, next).finish(&sound, &recognise),
                        );
                    }
                    None => {}
                }
            }
            if ear.speaking() {
                draft.go_on(ear.so_far(), ear.paused(), &recognise)?;
            }
            *echo.lock().unwrap_or_else(PoisonError::into_inner) = ear.echo();
            if open.broken() {
                microphone = None;
            }
        }
        if let Some(turn) = said.front_mut()
            && let Some(words) = turn.poll()?
        {
            if !turn.timed() {
                draft = Draft::new(false);
            }
            said.pop_front();
            let wait = if words.is_empty() {
                Duration::ZERO
            } else {
                HANDOVER
            };
            tell(Event::Words(words));
            go_on = Some(Instant::now() + wait);
        }
        if go_on.is_some_and(|at| Instant::now() >= at) && !ear.speaking() && said.is_empty() {
            played.paused.store(false, Ordering::Release);
            go_on = None;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    Ok(())
}

/// Recognises with the model in `dir`, one thing after the other: listening never waits for it.
fn recogniser(dir: PathBuf) -> impl Fn(Vec<f32>) -> Hearing {
    let (sounds, waiting) = mpsc::channel::<(Vec<f32>, Cancel, mpsc::Sender<Result<Words>>)>();
    // The recogniser takes one thing at a time: this waits for it, so that listening never does.
    std::thread::spawn(move || {
        for (sound, cancel, words) in waiting {
            if cancel.is_cancelled() {
                continue;
            }
            let dir = dir.clone();
            let (tell, told) = mpsc::channel();
            let asked = crate::worker().send(Command::Hear {
                dir,
                sound,
                cancel,
                words: tell,
            });
            if asked.is_ok()
                && let Ok(result) = told.recv()
            {
                let _ = words.send(result);
            }
        }
    });
    move |sound| {
        let (tell, words) = mpsc::channel();
        let cancel = Cancel::new();
        let _ = sounds.send((sound, cancel.clone(), tell));
        Hearing { words, cancel }
    }
}

pub struct Call {
    control: Arc<Control>,
    events: mpsc::Receiver<Event>,
}

impl Call {
    /// Opens the microphone and hears with the model in `dir`. `changed` is called from another thread whenever there
    /// is an event to `poll`.
    pub fn start(
        dir: PathBuf,
        device: Option<String>,
        changed: impl Fn() + Send + 'static,
    ) -> Result<Self> {
        let admission = BusyGuard::acquire()?;
        let control = Arc::new(Control::default());
        let (events_in, events) = mpsc::channel();
        let recognise = recogniser(dir);
        let mine = control.clone();
        std::thread::Builder::new()
            .name("nemo-call".into())
            .spawn(move || {
                let _admission = admission;
                IN_CALL.store(true, Ordering::Release);
                PLAYED.want(true);
                let tell = |event| {
                    let _ = events_in.send(event);
                    changed();
                };
                let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    listen(
                        &mine,
                        &ECHO,
                        &PLAYED,
                        || Capture::start(device.as_deref(), Arc::new(AtomicU32::new(0))),
                        recognise,
                        tell,
                    )
                }))
                .unwrap_or_else(|_| Err(anyhow::anyhow!("The call stopped unexpectedly")));
                PLAYED.want(false);
                IN_CALL.store(false, Ordering::Release);
                let _ = crate::worker().try_send(Command::Keep);
                if let Err(error) = result {
                    tell(Event::Failed(error.to_string()));
                }
            })
            .context("The call couldn't start")?;
        Ok(Self { control, events })
    }

    /// The microphone is closed until this is undone. The call goes on, and Nemo can still speak.
    pub fn mute(&self, muted: bool) {
        self.control.muted.store(muted, Ordering::Release);
    }
    pub fn poll(&mut self) -> Option<Event> {
        self.events.try_recv().ok()
    }
}

/// Hangs up.
impl Drop for Call {
    fn drop(&mut self) {
        self.control.hung_up.store(true, Ordering::Release);
    }
}

#[cfg(test)]
#[path = "call_tests.rs"]
pub(crate) mod tests;
