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
        let over = std::thread::spawn(move || {
            let (control, played, sound, broken, opened) = mine;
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
                    let recognised = recognised.clone();
                    if sound.is_empty() {
                        let _ = words.send(Ok(String::new()));
                    } else {
                        std::thread::spawn(move || {
                            let next = recognised.lock().unwrap().recv();
                            let _ = words.send(next.unwrap_or_else(|_| Ok(String::new())));
                        });
                    }
                    told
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
