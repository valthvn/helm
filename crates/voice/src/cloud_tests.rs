use std::{
    io::{BufRead, BufReader, Read, Write},
    net::TcpListener,
    sync::mpsc,
};

use super::*;

struct Asked {
    line: String,
    head: String,
    body: Vec<u8>,
}
impl Asked {
    fn json(&self) -> Value {
        serde_json::from_slice(&self.body).unwrap()
    }
    fn text(&self) -> String {
        String::from_utf8_lossy(&self.body).into_owned()
    }
}

/// A service on this computer that gives these answers, one for each request.
fn service(service: Service, answers: Vec<(u16, Vec<u8>)>) -> (Account, mpsc::Receiver<Asked>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = format!("http://{}", listener.local_addr().unwrap());
    let (tell, asked) = mpsc::channel();
    std::thread::spawn(move || {
        for (status, answer) in answers {
            let (stream, _) = listener.accept().unwrap();
            let mut stream = BufReader::new(stream);
            let (mut line, mut head, mut size) = (String::new(), String::new(), 0);
            stream.read_line(&mut line).unwrap();
            loop {
                let mut one = String::new();
                stream.read_line(&mut one).unwrap();
                if one.trim().is_empty() {
                    break;
                }
                if let Some(n) = one.to_lowercase().strip_prefix("content-length:") {
                    size = n.trim().parse().unwrap();
                }
                head.push_str(&one.to_lowercase());
            }
            let mut body = vec![0; size];
            stream.read_exact(&mut body).unwrap();
            let _ = tell.send(Asked { line, head, body });
            let mut stream = stream.into_inner();
            write!(
                stream,
                "HTTP/1.1 {status} x\r\ncontent-length: {}\r\nconnection: close\r\n\r\n",
                answer.len()
            )
            .unwrap();
            stream.write_all(&answer).unwrap();
        }
    });
    let account = Account {
        address,
        ..Account::new(service, Key::new("secret-key-1").unwrap())
    };
    (account, asked)
}
fn one(
    which: Service,
    status: u16,
    answer: impl Into<Vec<u8>>,
) -> (Account, mpsc::Receiver<Asked>) {
    service(which, vec![(status, answer.into())])
}
/// Nobody answers there.
fn gone(which: Service) -> Account {
    let free = TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap();
    Account {
        address: format!("http://{free}"),
        ..Account::new(which, Key::new("secret-key-1").unwrap())
    }
}

#[test]
fn each_service_is_sent_the_recording_its_own_way() {
    let hear = |which, answer: Value, language| {
        let (account, asked) = one(which, 200, answer.to_string());
        let text = account
            .hear(&[0.5; 1600], language, &Cancel::new())
            .unwrap();
        assert_eq!(text, "Range le port.");
        asked.recv().unwrap()
    };
    let words = json!({ "text": " Range le port. " });
    let it = hear(Service::OpenAi, words.clone(), Some("fr"));
    assert!(it.line.starts_with("POST /v1/audio/transcriptions "));
    assert!(it.head.contains("authorization: bearer secret-key-1"));
    assert!(it.text().contains("name=\"languages[]\"\r\n\r\nfr\r\n"));
    let it = hear(Service::Xai, words.clone(), Some("fr"));
    assert!(it.line.starts_with("POST /v1/stt "));
    let body = it.text();
    assert!(
        body.rfind("name=\"file\"") > body.rfind("name=\"language\""),
        "the file comes last"
    );
    assert!(body.contains("RIFF"));
    let it = hear(Service::ElevenLabs, words, None);
    assert!(it.head.contains("xi-api-key: secret-key-1") && !it.head.contains("authorization"));
    assert!(!it.text().contains("language_code"));
    let steps = json!({ "steps": [
        { "type": "thought" },
        { "type": "model_output", "content": [{ "type": "text", "text": "Range le port." }] },
    ] });
    let it = hear(Service::Gemini, steps, Some("fr"));
    let body = it.json();
    assert_eq!(body["store"], false, "Google keeps nothing");
    assert_eq!(
        body["generation_config"]["transcription_config"]["language_codes"],
        json!(["fr"])
    );
    let sent = BASE64_STANDARD
        .decode(body["input"][0]["data"].as_str().unwrap())
        .unwrap();
    let sound = read_wave(&mut &sent[..]).unwrap();
    assert_eq!((sound.rate, sound.samples.len()), (16_000, 1600));
}

#[test]
fn each_service_speaks_with_the_voice_chosen() {
    let pcm = [0_i16, 16384, -16384]
        .iter()
        .flat_map(|s| s.to_le_bytes())
        .collect::<Vec<_>>();
    let whole = Sound {
        samples: vec![0., 0.5, -0.5],
        rate: 24_000,
    };
    for (which, path) in [
        (Service::Xai, "POST /v1/tts "),
        (
            Service::ElevenLabs,
            "POST /v1/text-to-speech/eve?output_format=pcm_24000 ",
        ),
    ] {
        let (account, asked) = one(which, 200, pcm.clone());
        assert_eq!(
            account.say("Prêt.", Language::French, "eve").unwrap(),
            whole
        );
        let it = asked.recv().unwrap();
        assert!(it.line.starts_with(path), "{}", it.line);
        assert_eq!(it.json()["text"], "Prêt.");
    }
    let wave = BASE64_STANDARD.encode(wave(&whole.samples, 24_000));
    let steps = json!({ "steps": [{ "type": "model_output", "content": [{ "type": "audio", "data": wave }] }] });
    let (account, asked) = one(Service::Gemini, 200, steps.to_string());
    let sound = account.say("Prêt.", Language::French, "Charon").unwrap();
    assert_eq!((sound.rate, sound.samples.len()), (24_000, 3));
    let body = asked.recv().unwrap().json();
    assert_eq!(
        (
            &body["store"],
            &body["generation_config"]["speech_config"][0]["voice"]
        ),
        (&json!(false), &json!("Charon"))
    );
    assert!(
        gone(Service::Xai)
            .say("x", Language::French, "../voices")
            .unwrap_err()
            != Trouble::Unreachable
    );
    assert!(
        gone(Service::OpenAi)
            .say("x", Language::French, "eve")
            .is_err()
    );
}

#[test]
fn a_key_that_fails_says_why() {
    for (which, status, answer, why) in [
        (
            Service::Gemini,
            400,
            r#"{"error":{"message":"API key not valid. Please pass a valid API key.","status":"INVALID_ARGUMENT"}}"#,
            Trouble::Key,
        ),
        (
            Service::Xai,
            400,
            r#"{"code":"invalid-argument","error":"Incorrect API key provided: se***-1."}"#,
            Trouble::Key,
        ),
        (
            Service::OpenAi,
            401,
            r#"{"error":{"message":"Incorrect API key provided","code":"invalid_api_key"}}"#,
            Trouble::Key,
        ),
        (
            Service::OpenAi,
            429,
            r#"{"error":{"code":"insufficient_quota"}}"#,
            Trouble::Quota,
        ),
        (
            Service::ElevenLabs,
            401,
            r#"{"detail":{"status":"missing_permissions","message":"no"}}"#,
            Trouble::Right,
        ),
        (
            Service::ElevenLabs,
            401,
            r#"{"detail":{"status":"quota_exceeded"}}"#,
            Trouble::Quota,
        ),
        (Service::Xai, 403, "{}", Trouble::Right),
        (Service::Gemini, 503, "", Trouble::Down),
        (
            Service::Gemini,
            418,
            r#"{"error":{"message":"not with secret-key-1"}}"#,
            Trouble::Other("not with …".into()),
        ),
    ] {
        let (account, _asked) = one(which, status, answer);
        assert_eq!(account.check(), Err(why), "{which:?} {status}");
    }
    assert_eq!(gone(Service::Xai).check(), Err(Trouble::Unreachable));
    let (account, asked) = one(Service::OpenAi, 200, "{}");
    assert_eq!(account.check(), Ok(()));
    assert!(asked.recv().unwrap().line.starts_with("GET /v1/models "));
}

#[test]
fn a_key_is_never_shown_nor_sent_elsewhere() {
    let account = gone(Service::Xai);
    assert!(!format!("{account:?}").contains("secret"));
    for bad in ["", "short", "with a space in", "line\nbreak-break"] {
        assert!(Key::new(bad).is_none(), "{bad:?}");
    }
    assert_eq!(
        Key::new("  secret-key-1\n").unwrap().reveal(),
        "secret-key-1"
    );
    assert_eq!(
        Service::ALL.map(|s| Service::of_id(s.id())),
        Service::ALL.map(Some)
    );
}

#[test]
fn the_voices_of_a_service_are_listed() {
    let all = json!({ "voices": [{ "voice_id": "eve", "name": "Eve" }, { "voice_id": "../x", "name": "No" }] });
    let (account, _asked) = one(Service::ElevenLabs, 200, all.to_string());
    let eve = Speaks {
        id: "eve".into(),
        name: "Eve".into(),
    };
    assert_eq!(account.voices().unwrap(), [eve]);
    let gemini = gone(Service::Gemini).voices().unwrap();
    assert!(gemini.iter().any(|v| v.id == Service::Gemini.voice()));
}

struct Near(bool, Vec<String>);
impl Synth for Near {
    fn say(&mut self, sentence: &str, _: Language) -> anyhow::Result<Sound> {
        self.1.push(sentence.into());
        Ok(Sound {
            samples: vec![0.],
            rate: 22_050,
        })
    }
}
impl Here for Near {
    fn there(&self, _: Language) -> bool {
        self.0
    }
}

#[test]
fn a_service_that_stops_speaking_is_told_once_and_the_computer_goes_on() {
    let guest = |account| {
        Some(Guest {
            account,
            voice: "eve".into(),
        })
    };
    let (account, _asked) = service(Service::Xai, vec![(200, vec![0; 4]), (500, Vec::new())]);
    let mut voices = Voices::new(guest(account), Near(true, Vec::new()));
    let mut say = |sentence| voices.say(sentence, Language::French).unwrap().rate;
    assert_eq!(
        [say("Un."), say("Deux."), say("Trois.")],
        [24_000, 22_050, 22_050]
    );
    assert_eq!(
        voices.here.1,
        [
            "xAI ne répond plus. Je continue avec la voix de ton ordinateur. Deux.",
            "Trois."
        ]
    );
    let mut alone = Voices::new(guest(gone(Service::Gemini)), Near(false, Vec::new()));
    let why = alone.say("Un.", Language::English).unwrap_err().to_string();
    assert_eq!(why, "Gemini can't be reached");
}

#[test]
fn a_service_that_stops_listening_rests_and_is_told_once() {
    let ear = Ear::new();
    let account = gone(Service::Gemini);
    assert!(ear.give(Some(account.clone())) && !ear.give(Some(account.clone())));
    assert_eq!(ear.listener(), Some(account.clone()));
    ear.gave_way(&account);
    assert_eq!(ear.listener(), None);
    assert_eq!(
        (ear.stopped(), ear.stopped()),
        (Some(Service::Gemini), None)
    );
    ear.give(None);
    assert!(ear.give(Some(account.clone())));
    assert_eq!(ear.listener(), Some(account), "chosen again, asked again");
}

#[test]
fn hearing_stops_when_it_is_no_longer_wanted() {
    // Accepts, and never answers.
    let silent = TcpListener::bind("127.0.0.1:0").unwrap();
    let account = Account {
        address: format!("http://{}", silent.local_addr().unwrap()),
        ..gone(Service::Xai)
    };
    let cancel = Cancel::new();
    let mine = cancel.clone();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(100));
        mine.cancel();
    });
    let since = Instant::now();
    assert_eq!(
        account.hear(&[0.5; 1600], None, &cancel),
        Err(Trouble::Stopped)
    );
    assert!(since.elapsed() < Duration::from_secs(5));
}

/// The model of this computer, which must not be needed.
struct Unused;
impl crate::Model for Unused {
    fn transcribe(&mut self, _: Vec<f32>, _: u32, _: &Cancel) -> anyhow::Result<String> {
        Ok("here".into())
    }
}

#[test]
fn the_model_of_this_computer_is_only_loaded_when_no_service_listens() {
    use crate::Model as _;
    let ear: &'static Ear = Box::leak(Box::new(Ear::new()));
    let nowhere = std::path::Path::new("/nowhere");
    let sound = || vec![0.5; 48_000];
    let mut local = crate::Listener::new(nowhere, |_| Ok(Unused), ear).unwrap();
    assert_eq!(
        local.transcribe(sound(), 48_000, &Cancel::new()).unwrap(),
        "here"
    );
    let (account, _asked) = one(Service::OpenAi, 200, r#"{"text":"away"}"#);
    ear.give(Some(account));
    let load = |_: &std::path::Path| -> anyhow::Result<Unused> { panic!("not needed") };
    let mut away = crate::Listener::new(nowhere, load, ear).unwrap();
    assert!(
        away.hear(Vec::new(), &Cancel::new())
            .unwrap()
            .text
            .is_empty(),
        "nothing is sent of silence"
    );
    assert_eq!(
        away.transcribe(sound(), 48_000, &Cancel::new()).unwrap(),
        "away"
    );
    // Nobody left to listen: the person is told why.
    ear.give(Some(gone(Service::OpenAi)));
    let why = away
        .transcribe(sound(), 48_000, &Cancel::new())
        .unwrap_err()
        .to_string();
    assert_eq!(why, "OpenAI can't be reached");
}
