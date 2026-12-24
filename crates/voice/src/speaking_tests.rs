use super::*;
use std::time::Instant;

/// Every way of cutting `text` as it comes gives the same sentences.
fn said(text: &str) -> Vec<String> {
    let whole = Sentences::default().take(text, true);
    let mut typed = Sentences::default();
    let mut out = Vec::new();
    for (at, _) in text.char_indices() {
        out.extend(typed.take(&text[..at], false));
    }
    out.extend(typed.take(text, true));
    assert_eq!(out, whole, "written letter by letter: {text}");
    whole
}

#[test]
fn a_sentence_is_said_as_soon_as_it_is_whole() {
    let mut sentences = Sentences::default();
    assert!(sentences.take("Cap sur la bou", false).is_empty());
    assert!(
        sentences.take("Cap sur la boulangerie.", false).is_empty(),
        "it could be “boulangerie.fr”"
    );
    assert_eq!(
        sentences.take("Cap sur la boulangerie. Claude s'en", false),
        ["Cap sur la boulangerie."]
    );
    assert_eq!(
        sentences.take("Cap sur la boulangerie. Claude s'en occupe", true),
        ["Claude s'en occupe"]
    );
    assert!(
        sentences
            .take("Cap sur la boulangerie. Claude s'en occupe", true)
            .is_empty()
    );
}

#[test]
fn full_stops_inside_a_sentence_dont_cut_it() {
    assert_eq!(
        said("Passe à la version 3.5 sur helm.sh, M. Martin. Prêt ?"),
        ["Passe à la version 3.5 sur helm.sh, M. Martin.", "Prêt ?"]
    );
    assert_eq!(
        said("1. Le menu.\n2. Le panier."),
        ["1. Le menu.", "2. Le panier."]
    );
    assert_eq!(
        said("Il dit « c'est prêt. » Alors on y va !"),
        ["Il dit « c'est prêt. » Alors on y va !"]
    );
    assert_eq!(said("Really?! Yes… Go."), ["Really?!", "Yes…", "Go."]);
}

#[test]
fn what_lays_a_text_out_isnt_read() {
    assert_eq!(
        said("## Fini\n- **Claude** a `main.rs`\n- voir [la page](http://localhost:3000/a_b)"),
        ["Fini", "Claude a main.rs", "voir la page"]
    );
    assert_eq!(
        said("Lance ça :\n```sh\nrm -rf . \nls. Puis\n```\nEt voilà."),
        ["Lance ça :", "Et voilà."]
    );
    assert_eq!(said("…\n\n—\n"), Vec::<String>::new());
    assert_eq!(
        said("Vois https://helm.example/a.b maintenant."),
        ["Vois maintenant."]
    );
}

#[test]
fn an_answer_rewritten_shorter_doesnt_break() {
    let mut sentences = Sentences::default();
    assert_eq!(sentences.take("Un été chaud. Deux", false).len(), 1);
    assert!(sentences.take("Un é", true).is_empty());
}

#[test]
fn each_sentence_finds_its_voice() {
    use Language::{English, French};
    for (text, is) in [
        ("C'est parti, Claude prend la réservation.", French),
        ("Two agents are on it.", English),
        ("J'ai lancé deux agents.", French),
        ("Aye, both tasks are done.", English),
    ] {
        assert_eq!(language_of(text, French), is, "{text}");
        assert_eq!(language_of(text, English), is, "{text}");
    }
    assert_eq!(language_of("Ok.", French), French);
    assert_eq!(language_of("Ok.", English), English);
}

/// Speakers that keep what they were given.
#[derive(Clone, Default)]
struct Captured {
    heard: Arc<Mutex<Vec<f32>>>,
    /// How long each sound lasts.
    lasts: Duration,
}
impl Output for Captured {
    fn play(&mut self, sound: &Sound, stopped: &dyn Fn() -> bool) -> Result<()> {
        self.heard.lock().unwrap().extend(&sound.samples);
        let until = Instant::now() + self.lasts;
        while Instant::now() < until && !stopped() {
            std::thread::sleep(Duration::from_millis(2));
        }
        Ok(())
    }
}

/// Makes each sentence into one sample: its number of letters.
struct Letters;
impl Synth for Letters {
    fn say(&mut self, sentence: &str, _: Language) -> Result<Sound> {
        ensure!(sentence != "broken", "no voice");
        Ok(Sound {
            samples: vec![sentence.len() as f32],
            rate: 22_050,
        })
    }
}

fn until(speaker: &Speaker, wanted: impl Fn(&State) -> bool) {
    let deadline = Instant::now() + Duration::from_secs(20);
    while !wanted(&speaker.state()) {
        assert!(Instant::now() < deadline, "still {:?}", speaker.state());
        std::thread::sleep(Duration::from_millis(2));
    }
}

fn speaker(lasts: Duration) -> (Speaker, Arc<Mutex<Vec<f32>>>) {
    let out = Captured {
        lasts,
        ..Captured::default()
    };
    let heard = out.heard.clone();
    (Speaker::with(|| Letters, move || out, || {}), heard)
}

#[test]
fn sentences_are_heard_in_order_and_then_it_is_quiet() {
    let (speaker, heard) = speaker(Duration::from_millis(5));
    for sentence in ["a", "bb", "ccc", "dddd"] {
        speaker.say(sentence.into(), Language::French);
    }
    until(&speaker, |state| *state == State::Quiet);
    assert_eq!(*heard.lock().unwrap(), [1., 2., 3., 4.]);
}

#[test]
fn the_first_sentence_is_heard_before_the_second_is_known() {
    let (speaker, heard) = speaker(Duration::ZERO);
    speaker.say("a".into(), Language::French);
    until(&speaker, |state| *state == State::Quiet);
    assert_eq!(*heard.lock().unwrap(), [1.]);
    speaker.say("bb".into(), Language::French);
    until(&speaker, |state| *state == State::Quiet);
    assert_eq!(*heard.lock().unwrap(), [1., 2.]);
}

#[test]
fn stopping_silences_at_once_and_forgets_the_rest() {
    let (speaker, heard) = speaker(Duration::from_secs(60));
    for sentence in ["a", "bb", "ccc"] {
        speaker.say(sentence.into(), Language::French);
    }
    until(&speaker, |state| *state == State::Speaking);
    speaker.stop();
    assert_eq!(speaker.state(), State::Quiet);
    speaker.say("dddd".into(), Language::French);
    until(&speaker, |state| *state == State::Speaking);
    assert_eq!(*heard.lock().unwrap(), [1., 4.]);
}

#[test]
fn a_voice_that_fails_says_why_and_works_again_after() {
    let (speaker, heard) = speaker(Duration::ZERO);
    speaker.say("broken".into(), Language::French);
    until(
        &speaker,
        |state| matches!(state, State::Failed(why) if why == "no voice"),
    );
    speaker.say("a".into(), Language::French);
    until(&speaker, |state| *state == State::Quiet);
    assert_eq!(*heard.lock().unwrap(), [1.]);
}

#[test]
fn the_voice_is_offered_only_where_it_runs() {
    let made = cfg!(any(
        all(
            target_os = "linux",
            any(target_arch = "x86_64", target_arch = "aarch64")
        ),
        all(windows, target_arch = "x86_64")
    ));
    assert_eq!(voice().is_some(), made);
    let voice =
        voice().unwrap_or_else(|| serde_json::from_str(include_str!("../voice.json")).unwrap());
    assert!(
        voice
            .files
            .iter()
            .all(|f| f.sha256.len() == 64 && f.url.is_some() != f.path.is_some())
    );
    assert!(!installed(Path::new("/nowhere")));
}

#[test]
fn sounds_written_with_two_signs_are_left_out_of_the_settings() {
    let kept = readable(br#"{"phoneme_id_map":{"a":[14],"a\u026a":[161],"\u0153":[45]},"speaker_id_map":{"pierre":1}}"#).unwrap();
    let kept: serde_json::Value = serde_json::from_slice(&kept).unwrap();
    assert_eq!(
        kept,
        json!({"phoneme_id_map":{"a":[14],"œ":[45]},"speaker_id_map":{"pierre":1}})
    );
}

/// The whole way, with a recording as the microphone and captured sound as the speakers: it is heard, answered in
/// Nemo's voice, and what the speakers got is recognised as what Nemo said.
#[test]
#[ignore = "downloads the models"]
fn a_recording_is_heard_and_the_answer_said_in_its_language() {
    let root = std::env::var_os("HELM_ADE_VOICE_MODELS")
        .map(PathBuf::from)
        .unwrap_or_else(|| std::env::temp_dir().join("zeron-voice"));
    let voice = voice().expect("a voice for this system");
    let dir = root.join(&voice.id);
    if !installed(&dir) {
        download(&dir, &AtomicBool::new(false), |_| {}).unwrap();
    }
    let ears = crate::manifest();
    if !ears.installed(&root.join(&ears.id)) {
        ears.download(&root.join(&ears.id), &AtomicBool::new(false), |_| {})
            .unwrap();
    }
    let mut ears = crate::Recognizer::load(&root.join(&ears.id)).unwrap();
    let out = Captured::default();
    let heard = out.heard.clone();
    let speaker = Speaker::with(move || Piper::new(dir.clone()), move || out, || {});
    for (microphone, hears, answer, tells) in [
        (
            &include_bytes!("../testdata/fr-fleurs-1570.wav")[..],
            "lois fiscales",
            "C'est parti. Claude prend la réservation, et le travail avance bien.",
            "avance bien",
        ),
        (
            &include_bytes!("../testdata/en-fleurs-1548.wav")[..],
            "using a satellite",
            "Aye, on it. The booking page is ready, and both tasks are done.",
            "page is ready",
        ),
    ] {
        let microphone = hound::WavReader::new(microphone).unwrap();
        let rate = microphone.spec().sample_rate;
        let samples = microphone
            .into_samples::<i16>()
            .map(|s| f32::from(s.unwrap()) / 32768.)
            .collect();
        let request = ears.transcribe(samples, rate).unwrap();
        assert!(request.to_lowercase().contains(hears), "{request}");
        let language = language_of(&request, Language::English);

        heard.lock().unwrap().clear();
        let (mut sentences, asked, mut first) = (Sentences::default(), Instant::now(), None);
        for (at, _) in answer.char_indices().chain([(answer.len(), ' ')]) {
            for sentence in sentences.take(&answer[..at], at == answer.len()) {
                speaker.say(sentence, language);
                if first.is_none() {
                    until(&speaker, |state| *state != State::Preparing);
                    first = Some(asked.elapsed());
                }
            }
        }
        until(&speaker, |state| *state == State::Quiet);
        let said = ears
            .transcribe(heard.lock().unwrap().clone(), 22_050)
            .unwrap();
        println!("first sound after {first:?}; heard {request:?}; said {said:?}");
        assert!(said.to_lowercase().contains(tells), "{said}");
    }
}
