use super::*;
use crate::ear::tests::{nemo, person};

const RATE: usize = MODEL_RATE as usize;

/// A recording as the microphone, given faster than it lasts.
struct Recorded {
    sound: Arc<Mutex<VecDeque<f32>>>,
    broken: Arc<AtomicBool>,
}
impl Microphone for Recorded {
    fn rate(&self) -> u32 {
        MODEL_RATE
    }
    fn take(&mut self) -> Vec<f32> {
        let mut sound = self.sound.lock().unwrap();
        let some = (RATE / 5).min(sound.len());
        sound.drain(..some).collect()
    }
    fn broken(&self) -> bool {
        self.broken.swap(false, Ordering::AcqRel)
    }
}

struct Room {
    control: Arc<Control>,
    sound: Arc<Mutex<VecDeque<f32>>>,
    broken: Arc<AtomicBool>,
    played: Arc<Played>,
    opened: Arc<AtomicU32>,
    /// What is recognised, one after the other.
    words: mpsc::Sender<Result<String>>,
    /// How much sound was given to recognise each time, and whether it was given up.
    asked: Arc<Mutex<Vec<(usize, Cancel)>>>,
    events: mpsc::Receiver<Event>,
    over: std::thread::JoinHandle<Result<()>>,
}

impl Room {
    fn new() -> Self {
        let (control, played) = (Arc::<Control>::default(), Arc::<Played>::default());
        played.want(true);
        let (sound, broken, opened) = (
            Arc::<Mutex<VecDeque<f32>>>::default(),
            Arc::<AtomicBool>::default(),
            Arc::<AtomicU32>::default(),
        );
        let (words, recognised) = mpsc::channel::<Result<String>>();
        let (tell, events) = mpsc::channel();
        let mine = (
            control.clone(),
            played.clone(),
            sound.clone(),
            broken.clone(),
            opened.clone(),
        );
        let asked = Arc::<Mutex<Vec<(usize, Cancel)>>>::default();
        let kept = asked.clone();
        let over = std::thread::spawn(move || {
            let (control, played, sound, broken, opened) = mine;
            let asked = kept;
            let recognised = Arc::new(Mutex::new(recognised));
            listen(
                &control,
                &Mutex::new(Echo::None),
                &played,
                || {
                    opened.fetch_add(1, Ordering::AcqRel);
                    Ok(Recorded {
                        sound: sound.clone(),
                        broken: broken.clone(),
                    })
                },
                |sound| {
                    let (words, told) = mpsc::channel();
                    let cancel = Cancel::new();
                    asked.lock().unwrap().push((sound.len(), cancel.clone()));
                    let recognised = recognised.clone();
                    if sound.is_empty() {
                        let _ = words.send(Ok(Words::default()));
                    } else {
                        let stop = cancel.clone();
                        std::thread::spawn(move || {
                            // What was cancelled takes no words.
                            while !stop.is_cancelled() {
                                let next = recognised.lock().unwrap().try_recv();
                                if let Ok(next) = next {
                                    let _ = words.send(next.map(|text| Words { text, ends: Vec::new() }));
                                    return;
                                }
                                std::thread::sleep(Duration::from_millis(2));
                            }
                        });
                    }
                    Hearing { words: told, cancel }
                },
                |event| {
                    let _ = tell.send(event);
                },
            )
        });
        let room = Self {
            control,
            sound,
            broken,
            played,
            opened,
            words,
            asked,
            events,
            over,
        };
        assert_eq!(room.next(), Event::Listening);
        room
    }
    fn next(&self) -> Event {
        self.events.recv_timeout(Duration::from_secs(20)).unwrap()
    }
    fn say(&self, sound: &[f32]) {
        let mut waiting = self.sound.lock().unwrap();
        waiting.extend(sound);
        waiting.extend(std::iter::repeat_n(0., RATE * 3 / 2));
    }
    fn quiet(&self) {
        let until = Instant::now() + Duration::from_secs(20);
        while !self.sound.lock().unwrap().is_empty() {
            assert!(Instant::now() < until);
            std::thread::sleep(Duration::from_millis(5));
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    fn paused(&self, wanted: bool) {
        let until = Instant::now() + Duration::from_secs(20);
        while self.played.paused.load(Ordering::Acquire) != wanted {
            assert!(Instant::now() < until, "paused: {}", !wanted);
            std::thread::sleep(Duration::from_millis(2));
        }
    }
    fn hang_up(self) -> Result<()> {
        self.control.hung_up.store(true, Ordering::Release);
        self.over.join().unwrap()
    }
}

#[test]
fn each_thing_said_comes_out_as_words_with_no_key() {
    let room = Room::new();
    for words in ["range le port", "et lance les tests"] {
        room.say(&person());
        assert_eq!(room.next(), Event::Voice);
        assert_eq!(room.next(), Event::Finished);
        room.words.send(Ok(words.into())).unwrap();
        assert_eq!(room.next(), Event::Words(words.into()));
    }
    room.hang_up().unwrap();
}

#[test]
fn nemo_stops_for_a_voice_and_goes_on_when_it_was_no_words() {
    let room = Room::new();
    room.paused(false);
    room.say(&nemo());
    assert_eq!(room.next(), Event::Voice);
    room.paused(true);
    assert_eq!(room.next(), Event::Finished);
    assert!(room.played.paused.load(Ordering::Acquire));
    room.words.send(Ok(String::new())).unwrap();
    assert_eq!(room.next(), Event::Words(String::new()));
    room.paused(false);
    room.hang_up().unwrap();
}

#[test]
fn muted_the_microphone_is_closed_and_nothing_is_heard() {
    let room = Room::new();
    room.control.muted.store(true, Ordering::Release);
    std::thread::sleep(Duration::from_millis(100));
    room.say(&person());
    std::thread::sleep(Duration::from_millis(200));
    assert!(room.events.try_recv().is_err());
    room.sound.lock().unwrap().clear();
    room.control.muted.store(false, Ordering::Release);
    assert_eq!(room.next(), Event::Listening);
    assert_eq!(room.opened.load(Ordering::Acquire), 2);
    room.say(&person());
    assert_eq!(room.next(), Event::Voice);
    room.hang_up().unwrap();
}

#[test]
fn an_unplugged_microphone_is_replaced_and_a_missing_model_ends_the_call() {
    let room = Room::new();
    room.broken.store(true, Ordering::Release);
    assert_eq!(room.next(), Event::Listening);
    room.say(&person());
    assert_eq!(room.next(), Event::Voice);
    assert_eq!(room.next(), Event::Finished);
    room.quiet();
    room.words.send(Err(anyhow::anyhow!("no model"))).unwrap();
    assert_eq!(room.over.join().unwrap().unwrap_err().to_string(), "no model");
}

#[test]
fn words_are_recognised_at_a_pause_before_the_end_and_dropped_when_the_person_goes_on() {
    let room = Room::new();
    let first = person()[..2 * RATE].to_vec();
    {
        let mut sound = room.sound.lock().unwrap();
        sound.extend(&first);
        sound.extend(std::iter::repeat_n(0., RATE * 2 / 5));
        sound.extend(&first);
        sound.extend(std::iter::repeat_n(0., RATE / 2));
    }
    assert_eq!(room.next(), Event::Voice);
    room.quiet();
    // The turn isn't over, and all of it is being recognised.
    assert!(room.events.try_recv().is_err());
    let asked = room.asked.lock().unwrap().clone();
    let (whole, going_on) = asked.last().unwrap();
    assert!(*whole > 4 * RATE && !going_on.is_cancelled(), "{whole}");
    let given_up = &asked[1..asked.len() - 1];
    assert!(!given_up.is_empty() && given_up.iter().all(|(_, cancel)| cancel.is_cancelled()));
    room.words.send(Ok("range le port".into())).unwrap();
    std::thread::sleep(Duration::from_millis(50));
    room.say(&[]);
    assert_eq!(room.next(), Event::Finished);
    assert_eq!(room.next(), Event::Words("range le port".into()));
    assert_eq!(room.asked.lock().unwrap().len(), asked.len(), "nothing recognised again");
    room.hang_up().unwrap();
}

/// A microphone that gives what is said at the pace it is said, with a quiet room between two requests.
struct Live {
    began: Instant,
    sound: Vec<f32>,
    given: usize,
}
impl Microphone for Live {
    fn rate(&self) -> u32 {
        MODEL_RATE
    }
    fn take(&mut self) -> Vec<f32> {
        let now = (self.began.elapsed().as_secs_f64() * RATE as f64) as usize;
        let from = std::mem::replace(&mut self.given, now);
        (from..now).map(|at| self.sound.get(at).copied().unwrap_or(0.)).collect()
    }
    fn broken(&self) -> bool {
        false
    }
}

/// What the model in `dir` hears of each request in a call, and how long after its last word.
pub(crate) fn timed(dir: PathBuf, requests: &[(&str, Vec<f32>)]) -> Vec<(String, Duration)> {
    let mut sound = vec![0.; 4 * RATE];
    let mut ends = Vec::new();
    for (_, said) in requests {
        sound.extend(said);
        let quiet = said.iter().rev().take_while(|s| s.abs() < 0.01).count();
        ends.push(Duration::from_secs_f64((sound.len() - quiet) as f64 / RATE as f64));
        sound.extend(std::iter::repeat_n(0., 4 * RATE));
    }
    let (control, played) = (Arc::<Control>::default(), Played::default());
    let (tell, events) = mpsc::channel();
    let began = Instant::now();
    let mine = control.clone();
    let over = std::thread::spawn(move || {
        let recognise = recogniser(dir);
        listen(
            &mine,
            &Mutex::new(Echo::None),
            &played,
            || Ok(Live { began, sound: sound.clone(), given: 0 }),
            recognise,
            |event| {
                let _ = tell.send((event, began.elapsed()));
            },
        )
    });
    let mut out = Vec::new();
    while out.len() < ends.len() {
        let (event, at) = events.recv_timeout(Duration::from_secs(60)).unwrap();
        if let Event::Words(words) = event {
            let end = ends[out.len()];
            out.push((words, at.saturating_sub(end)));
        }
    }
    control.hung_up.store(true, Ordering::Release);
    over.join().unwrap().unwrap();
    out
}
