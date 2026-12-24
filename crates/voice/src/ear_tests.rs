use super::*;

fn clip(wav: &[u8]) -> Vec<f32> {
    (hound::WavReader::new(wav).unwrap().into_samples::<i16>())
        .map(|s| f32::from(s.unwrap()) / 32768.)
        .collect()
}
pub(crate) fn person() -> Vec<f32> {
    // Without the second of silence it begins with.
    clip(include_bytes!("../testdata/en-fleurs-1548.wav")).split_off(RATE)
}
pub(crate) fn nemo() -> Vec<f32> {
    clip(include_bytes!("../testdata/fr-fleurs-1570.wav"))
}

struct Noise(u64);
impl Noise {
    fn next(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0 as f32 / u64::MAX as f32 * 2. - 1.
    }
}

/// `sound` as a microphone gets it from speakers across a room: late, with reflections, and bent by small speakers.
fn across_a_room(sound: &[f32], late: usize, gain: f32) -> Vec<f32> {
    let mut noise = Noise(7);
    let mut out = vec![0.; sound.len() + late + 3200];
    for k in (0..3200).step_by(7) {
        let strength = if k == 0 {
            1.
        } else {
            noise.next() * 0.12 * (-(k as f32) / 600.).exp()
        };
        for (i, s) in sound.iter().enumerate() {
            out[i + k + late] += s * strength * gain;
        }
    }
    out.iter().map(|s| (s * 1.5).tanh() / 1.5).collect()
}

struct Scene {
    played: Vec<f32>,
    heard: Vec<f32>,
}
impl Scene {
    fn new(seconds: usize) -> Self {
        let mut noise = Noise(99);
        Self {
            played: vec![0.; seconds * RATE],
            heard: (0..seconds * RATE).map(|_| noise.next() * 0.001).collect(),
        }
    }
    fn add(to: &mut [f32], at: usize, sound: &[f32]) {
        for (to, s) in to[at..].iter_mut().zip(sound) {
            *to += s;
        }
    }
    /// What happened and when, in seconds.
    fn run(&self, ear: &mut Ear) -> Vec<(f32, Heard)> {
        (self.played.chunks_exact(STEP).zip(self.heard.chunks_exact(STEP)))
            .enumerate()
            .filter_map(|(i, (played, heard))| {
                let event = ear
                    .hear(played.try_into().unwrap(), heard.try_into().unwrap())
                    .unwrap()?;
                Some((i as f32 / 100., event))
            })
            .filter(|(_, event)| !matches!(event, Heard::Pause))
            .collect()
    }
}

#[test]
fn a_sentence_ends_by_itself_and_is_whole() {
    let mut scene = Scene::new(12);
    Scene::add(&mut scene.heard, 2 * RATE, &person());
    let events = scene.run(&mut Ear::new(Echo::Unknown));
    let [(began, Heard::Voice), (ended, Heard::Turn(sound))] = &events[..] else {
        panic!("{} events", events.len())
    };
    let length = person().len() as f32 / RATE as f32;
    assert!((2.0..2.6).contains(began), "{began}");
    assert!((length..2.0 + length + 1.0).contains(ended), "{ended}");
    assert!(sound.len() as f32 / RATE as f32 > length - 0.5);
}

#[test]
fn a_knock_or_a_quiet_room_is_nobody() {
    let mut scene = Scene::new(8);
    for at in [2, 4, 5] {
        let mut noise = Noise(3);
        let knock: Vec<f32> = (0..ms(60)).map(|_| noise.next() * 0.5).collect();
        Scene::add(&mut scene.heard, at * RATE, &knock);
    }
    assert!(scene.run(&mut Ear::new(Echo::None)).is_empty());
}

#[test]
fn nemo_isnt_heard_by_themself_but_someone_speaking_over_them_is() {
    let speech = nemo();
    let again = RATE + speech.len();
    // From wired speakers near the microphone to wireless ones far from it.
    for (late, gain) in [(ms(5), 0.3), (ms(50), 0.6), (ms(130), 0.3), (ms(350), 0.1)] {
        let mut scene = Scene::new(18);
        for at in [RATE / 2, again] {
            Scene::add(&mut scene.played, at, &speech);
        }
        let echo = across_a_room(&scene.played, late, gain);
        Scene::add(&mut scene.heard, 0, &echo);
        let mut ear = Ear::new(Echo::Unknown);
        let events = scene.run(&mut ear);
        assert!(events.is_empty(), "{late}: heard themself at {:?}", events[0].0);
        let Echo::After(at) = ear.echo() else {
            panic!("{late}: no echo found")
        };
        assert!(at.abs_diff(EARLIEST + late) < ms(3), "{late}: found at {at}");

        let over = again + 2 * RATE;
        Scene::add(&mut scene.heard, over, &person());
        let events = scene.run(&mut Ear::new(Echo::Unknown));
        let began = over as f32 / RATE as f32;
        assert!(matches!(events[0].1, Heard::Voice));
        assert!((began..began + 0.9).contains(&events[0].0), "{late}: {}", events[0].0);
        assert!(events.iter().any(|(_, e)| matches!(e, Heard::Turn(_))));
        // As in the next call, which knows from the start.
        let mut known = Ear::new(ear.echo());
        assert!(matches!(scene.run(&mut known)[0].1, Heard::Voice));
    }
}

#[test]
fn with_headphones_nemo_can_be_spoken_over_once_no_echo_is_found() {
    let speech = nemo();
    let mut scene = Scene::new(18);
    for at in [RATE / 2, RATE + speech.len()] {
        Scene::add(&mut scene.played, at, &speech);
    }
    let over = 3 * RATE + speech.len();
    Scene::add(&mut scene.heard, over, &person());
    let mut ear = Ear::new(Echo::Unknown);
    let events = scene.run(&mut ear);
    assert_eq!(ear.echo(), Echo::None);
    assert!(matches!(events[0].1, Heard::Voice));
    assert!(events[0].0 >= over as f32 / RATE as f32, "{}", events[0].0);
}
