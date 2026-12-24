use super::*;

fn clip(wav: &[u8]) -> (Vec<f32>, u32) {
    let wav = hound::WavReader::new(wav).unwrap();
    let rate = wav.spec().sample_rate;
    let samples = wav
        .into_samples::<i16>()
        .map(|s| s.unwrap() as f32 / 32768.)
        .collect();
    (samples, rate)
}

#[test]
#[ignore = "downloads the models"]
fn model_each_transcribes_english_and_french() {
    let root = std::env::var_os("HELM_ADE_VOICE_MODELS")
        .map(PathBuf::from)
        .unwrap_or_else(|| std::env::temp_dir().join("zeron-voice"));
    for m in models() {
        let dir = root.join(&m.id);
        if !m.installed(&dir) {
            m.download(&dir, &AtomicBool::new(false), |_| {}).unwrap();
        }
        for load in ["first load", "reload"] {
            let started = Instant::now();
            drop(Recognizer::load(&dir).unwrap());
            println!("{}: {load} {:?}", m.name, started.elapsed());
        }
        let mut model = Recognizer::load(&dir).unwrap();
        if m.files
            .iter()
            .any(|f| f.role.as_deref() == Some("language"))
        {
            model.speaks(&["de", "en"]);
            let (samples, rate) = clip(include_bytes!("../testdata/en-fleurs-1548.wav"));
            let short = samples[..rate as usize * 5 / 2].to_vec();
            let text = model.transcribe(short, rate).unwrap();
            println!("{}: short clip: {text}", m.name);
            assert!(
                text.to_lowercase().contains("when you call"),
                "{}: {text:?}",
                m.name
            );
        }
        model.speaks(&["en"]);
        for (wav, says) in [
            (
                &include_bytes!("../testdata/en-fleurs-1548.wav")[..],
                [
                    "when you call someone who is thousands of miles away",
                    "you are using a satellite",
                ],
            ),
            (
                &include_bytes!("../testdata/fr-fleurs-1570.wav")[..],
                [
                    "pouvoir de déroger aux lois fiscales",
                    "droits de douane entre les états",
                ],
            ),
        ] {
            let (samples, rate) = clip(wav);
            let started = Instant::now();
            let text = model.transcribe(samples, rate).unwrap();
            println!("{}: {:?}: {text}", m.name, started.elapsed());
            assert!(
                text.starts_with(char::is_uppercase) && text.ends_with('.'),
                "{}: {text:?}",
                m.name
            );
            let heard = text.to_lowercase().replace(',', "");
            for words in says {
                assert!(
                    heard.contains(words),
                    "{}: {words:?} not in {text:?}",
                    m.name
                );
            }
        }
    }
}

/// The part of an answer's wait that is spent on this computer. Requests are said by Nemo's own voice: this measures
/// time, not how well a person is understood.
#[test]
#[ignore = "needs the dictation model and Nemo's voice"]
fn latency_of_a_call() {
    use crate::speaking::{Language, Piper, Synth};
    let root = PathBuf::from(std::env::var_os("HELM_ADE_VOICE_MODELS").unwrap());
    let mut piper = Piper::new(root.clone(), crate::speaking::Cast::of("pierre", "john"));
    let answer = "À vos ordres, je lance deux agents.";
    piper.say(answer, Language::French).unwrap();
    let requests = [
        ("Où en est le jeu ?", Language::French),
        ("Ajoute une page de réservation au site de la boulangerie, et corrige les virages du jeu.", Language::French),
        ("Pousse la branche sur GitHub et ouvre une pull request avec Claude Code.", Language::French),
        ("Lance Codex sur le projet TypeScript, puis regarde le README et le backend.", Language::French),
        ("Le site de la boulangerie est trop lent sur mobile, regarde pourquoi, corrige ce que tu trouves, et lance les tests avant de me le montrer.", Language::French),
        ("Where does the bakery site stand?", Language::English),
        ("Push the branch to GitHub, open a pull request, and ask Codex to review the TypeScript backend.", Language::English),
    ];
    let sounds = requests.map(|(text, language)| {
        let sound = piper.say(text, language).unwrap();
        (text, resample::for_model(sound.samples, sound.rate).unwrap())
    });
    let (mut known, mut spoken) = (Vec::new(), Vec::new());
    for (text, wait) in crate::call::tests::timed(root.join(manifest().id), &sounds) {
        let started = Instant::now();
        piper.say(answer, Language::French).unwrap();
        let said = started.elapsed();
        println!("words_ms={} sentence_ms={} {}", wait.as_millis(), said.as_millis(), words::put_right(&text));
        known.push(wait);
        spoken.push(said);
    }
    for (what, times) in [("words", &mut known), ("first sentence", &mut spoken)] {
        times.sort();
        println!("{what}: median {:?}, most {:?}", times[times.len() / 2], times[times.len() - 1]);
    }
}
