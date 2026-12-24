//! Voice services reached with the person's own key, instead of the models on this computer: one to listen, one to
//! speak, each only where the service offers it. What they get of the person's voice leaves this computer.
//!
//! Checked against each service's documentation on 24 December 2026. OpenAI only listens: its speech endpoint shuts
//! down on 6 January 2027 (https://developers.openai.com/api/docs/deprecations.md#2026-10-01-text-to-speech-models).

use std::{
    fmt,
    sync::{Mutex, MutexGuard, PoisonError},
    time::{Duration, Instant},
};

use base64::{Engine, prelude::BASE64_STANDARD};
use serde_json::{Value, json};

use crate::{
    Cancel,
    speaking::{Language, Sound, Synth, read_wave},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Service {
    Gemini,
    Xai,
    OpenAi,
    ElevenLabs,
}

impl Service {
    pub const ALL: [Self; 4] = [Self::Gemini, Self::Xai, Self::OpenAi, Self::ElevenLabs];
    pub fn id(self) -> &'static str {
        match self {
            Self::Gemini => "gemini",
            Self::Xai => "xai",
            Self::OpenAi => "openai",
            Self::ElevenLabs => "elevenlabs",
        }
    }
    pub fn of_id(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|s| s.id() == id)
    }
    pub fn name(self) -> &'static str {
        match self {
            Self::Gemini => "Gemini",
            Self::Xai => "xAI",
            Self::OpenAi => "OpenAI",
            Self::ElevenLabs => "ElevenLabs",
        }
    }
    pub fn speaks(self) -> bool {
        self != Self::OpenAi
    }
    /// Who speaks until the person chooses. Empty for a service that doesn't.
    pub fn voice(self) -> &'static str {
        match self {
            Self::Gemini => "Charon",
            Self::Xai => "eve",
            Self::OpenAi => "",
            Self::ElevenLabs => "JBFqnCBsd6RMkjVDRZzb",
        }
    }
    /// Where a key is made.
    pub fn keys_page(self) -> &'static str {
        match self {
            Self::Gemini => "https://aistudio.google.com/apikeys",
            Self::Xai => "https://console.x.ai",
            Self::OpenAi => "https://platform.openai.com/api-keys",
            Self::ElevenLabs => "https://elevenlabs.io/app/settings/api-keys",
        }
    }
    fn address(self) -> &'static str {
        match self {
            Self::Gemini => "https://generativelanguage.googleapis.com",
            Self::Xai => "https://api.grok.com",
            Self::OpenAi => "https://api.openai.com",
            Self::ElevenLabs => "https://api.elevenlabs.io",
        }
    }
}

/// What went wrong, for the person to know what to do.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Trouble {
    /// The service doesn't know this key.
    Key,
    /// The key may not do this.
    Right,
    /// No credit left, or too much asked at once.
    Quota,
    /// The service itself has a problem.
    Down,
    Unreachable,
    Stopped,
    Other(String),
}

impl Trouble {
    pub fn code(&self) -> &'static str {
        match self {
            Self::Key => "key",
            Self::Right => "right",
            Self::Quota => "quota",
            Self::Down => "down",
            Self::Unreachable => "unreachable",
            Self::Stopped => "stopped",
            Self::Other(_) => "other",
        }
    }
    fn says(&self, service: Service) -> String {
        let name = service.name();
        match self {
            Self::Key => format!("{name} doesn't recognise this key"),
            Self::Right => format!("This key isn't allowed to do this at {name}"),
            Self::Quota => format!("{name} refuses for now: no credit left, or too many requests"),
            Self::Down => format!("{name} has a problem at the moment"),
            Self::Unreachable => format!("{name} can't be reached"),
            Self::Stopped => "Stopped".into(),
            Self::Other(why) => format!("{name}: {why}"),
        }
    }
    fn of(status: u16, body: &[u8], key: &str) -> Self {
        let said: Value = serde_json::from_slice(body).unwrap_or_default();
        // Each has its own way to say it.
        let why = [
            "/error/message",
            "/error",
            "/detail/message",
            "/detail",
            "/message",
        ]
        .iter()
        .find_map(|at| said.pointer(at)?.as_str())
        .unwrap_or_default();
        let low = String::from_utf8_lossy(body).to_lowercase();
        match status {
            _ if low.contains("missing_permissions") => Self::Right,
            _ if low.contains("quota") || low.contains("insufficient") => Self::Quota,
            401 => Self::Key,
            400 | 403 if low.contains("api key") || low.contains("api_key_invalid") => Self::Key,
            402 | 429 => Self::Quota,
            403 => Self::Right,
            500.. => Self::Down,
            _ if why.is_empty() => Self::Other(format!("error {status}")),
            _ => Self::Other(why.replace(key, "…").chars().take(200).collect()),
        }
    }
}

/// A key is never shown, whole or in part.
#[derive(Clone, PartialEq, Eq)]
pub struct Key(String);
impl Key {
    pub fn new(key: &str) -> Option<Self> {
        let key = key.trim();
        let fits = (8..=512).contains(&key.len()) && key.chars().all(|c| c.is_ascii_graphic());
        fits.then(|| Self(key.to_owned()))
    }
    /// To write it in the person's own file, and nowhere else.
    pub fn reveal(&self) -> &str {
        &self.0
    }
}
impl fmt::Debug for Key {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Key(…)")
    }
}

/// A service and the person's key for it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Account {
    pub service: Service,
    key: Key,
    address: String,
}

/// Someone a service can speak as, in any language.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Speaks {
    pub id: String,
    pub name: String,
}

type Answer<T> = Result<T, Trouble>;

const CONNECT: Duration = Duration::from_secs(8);
/// Past this the person has waited enough: a minute of speech at most to hear, one sentence to say.
const HEARS: Duration = Duration::from_secs(25);
const SAYS: Duration = Duration::from_secs(12);
/// A minute of sound, twice over.
const MOST: usize = 24 << 20;

enum Body {
    None,
    Json(Value),
    Form(Vec<(&'static str, String)>, Vec<u8>),
}

impl Account {
    pub fn new(service: Service, key: Key) -> Self {
        Self {
            service,
            key,
            address: service.address().into(),
        }
    }
    pub fn key(&self) -> &Key {
        &self.key
    }

    fn ask(
        &self,
        path: &str,
        body: Body,
        within: Duration,
        stopped: &dyn Fn() -> bool,
    ) -> Answer<Vec<u8>> {
        let unreachable = |_| Trouble::Unreachable;
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .map_err(|_| Trouble::Unreachable)?;
        runtime.block_on(async {
            let client = reqwest::Client::builder()
                .connect_timeout(CONNECT)
                .timeout(within)
                // A key goes nowhere but to its service.
                .redirect(reqwest::redirect::Policy::none())
                .build()
                .map_err(unreachable)?;
            let url = format!("{}{path}", self.address);
            let asked = match body {
                Body::None => client.get(url),
                Body::Json(body) => client.post(url).json(&body),
                Body::Form(fields, wave) => {
                    let (kind, body) = form(&fields, &wave);
                    client.post(url).header("content-type", kind).body(body)
                }
            };
            let (header, value) = match self.service {
                Service::Gemini => ("x-goog-api-key", self.key.0.clone()),
                Service::ElevenLabs => ("xi-api-key", self.key.0.clone()),
                Service::Xai | Service::OpenAi => {
                    ("authorization", format!("Bearer {}", self.key.0))
                }
            };
            let mut value =
                reqwest::header::HeaderValue::from_str(&value).map_err(|_| Trouble::Key)?;
            value.set_sensitive(true);
            let answered = async {
                let mut answer = asked
                    .header(header, value)
                    .send()
                    .await
                    .map_err(unreachable)?;
                let status = answer.status();
                let mut got = Vec::new();
                while let Some(piece) = answer.chunk().await.map_err(unreachable)? {
                    got.extend_from_slice(&piece);
                    if got.len() > MOST {
                        return Err(Trouble::Other("the answer is too long".into()));
                    }
                }
                if status.is_success() {
                    Ok(got)
                } else {
                    Err(Trouble::of(status.as_u16(), &got, &self.key.0))
                }
            };
            let stop = async {
                while !stopped() {
                    tokio::time::sleep(Duration::from_millis(40)).await;
                }
            };
            tokio::select! {
                answer = answered => answer,
                () = stop => Err(Trouble::Stopped),
            }
        })
    }

    fn json(
        &self,
        path: &str,
        body: Body,
        within: Duration,
        stopped: &dyn Fn() -> bool,
    ) -> Answer<Value> {
        serde_json::from_slice(&self.ask(path, body, within, stopped)?)
            .map_err(|_| Trouble::Other("the answer can't be read".into()))
    }

    /// Whether the service takes the key. Costs nothing.
    pub fn check(&self) -> Answer<()> {
        let path = match self.service {
            Service::Gemini => "/v1beta/models?pageSize=1",
            Service::Xai => "/v1/tts/voices",
            Service::OpenAi => "/v1/models",
            Service::ElevenLabs => "/v2/voices?page_size=1",
        };
        self.ask(path, Body::None, SAYS, &|| false).map(|_| ())
    }

    pub fn voices(&self) -> Answer<Vec<Speaks>> {
        let (path, id) = match self.service {
            Service::OpenAi => return Ok(Vec::new()),
            Service::Gemini => {
                return Ok((GEMINI_VOICES.iter())
                    .map(|name| Speaks {
                        id: (*name).into(),
                        name: (*name).into(),
                    })
                    .collect());
            }
            Service::Xai => ("/v1/tts/voices", "voice_id"),
            Service::ElevenLabs => ("/v2/voices?page_size=100&sort=name", "voice_id"),
        };
        let all = self.json(path, Body::None, SAYS, &|| false)?;
        Ok((all["voices"].as_array().into_iter().flatten())
            .filter_map(|v| {
                let id = v[id].as_str().filter(|id| plain(id))?;
                Some(Speaks {
                    id: id.into(),
                    name: v["name"].as_str().unwrap_or(id).into(),
                })
            })
            .collect())
    }

    /// What was said in `sound`, at the models' rate. `language` when it is known in advance.
    pub(crate) fn hear(
        &self,
        sound: &[f32],
        language: Option<&str>,
        cancel: &Cancel,
    ) -> Answer<String> {
        let wave = wave(sound, crate::resample::MODEL_RATE);
        let stopped = || cancel.is_cancelled();
        let mut fields = Vec::new();
        let mut field = |name, value: &str| fields.push((name, value.to_owned()));
        let path = match self.service {
            Service::Gemini => {
                let languages: Vec<&str> = language.into_iter().collect();
                let said = self.json(
                    "/v1beta/interactions",
                    Body::Json(json!({
                        "model": "gemini-transcribe-1",
                        // Google would keep the recording otherwise.
                        "store": false,
                        "input": [{ "type": "audio", "data": BASE64_STANDARD.encode(wave), "mime_type": "audio/wav" }],
                        "generation_config": { "transcription_config": { "language_codes": languages } },
                    })),
                    HEARS,
                    &stopped,
                )?;
                return Ok(given(&said, "text", "text").concat().trim().to_owned());
            }
            Service::OpenAi => {
                field("model", "gpt-transcribe");
                if let Some(language) = language {
                    field("languages[]", language);
                }
                "/v1/audio/transcriptions"
            }
            Service::Xai => {
                field("model", "grok-voice-transcribe-2.0");
                if let Some(language) = language {
                    field("language", language);
                }
                "/v1/stt"
            }
            Service::ElevenLabs => {
                field("model_id", "scribe_v3");
                field("tag_audio_events", "false");
                if let Some(language) = language {
                    field("language_code", language);
                }
                "/v1/speech-to-text"
            }
        };
        let said = self.json(path, Body::Form(fields, wave), HEARS, &stopped)?;
        match said["text"].as_str() {
            Some(text) => Ok(text.trim().to_owned()),
            None => Err(Trouble::Other("the answer has no words".into())),
        }
    }

    pub fn say(&self, text: &str, language: Language, voice: &str) -> Answer<Sound> {
        const RATE: u32 = 24_000;
        if !plain(voice) {
            return Err(Trouble::Other("no such voice".into()));
        }
        let (path, body) = match self.service {
            Service::OpenAi => return Err(Trouble::Other("it no longer speaks".into())),
            Service::Gemini => {
                let said = self.json(
                    "/v1beta/interactions",
                    Body::Json(json!({
                        "model": "gemini-3.8-flash-lite-tts",
                        "store": false,
                        "input": [{ "type": "user_input", "content": [{ "type": "text", "text": text }] }],
                        "response_format": { "type": "audio" },
                        "generation_config": { "speech_config": [{ "voice": voice }] },
                    })),
                    SAYS,
                    &|| false,
                )?;
                let sound = given(&said, "audio", "data").pop().unwrap_or_default();
                return BASE64_STANDARD
                    .decode(sound)
                    .ok()
                    .and_then(|wave| read_wave(&mut &wave[..]).ok())
                    .ok_or_else(|| Trouble::Other("the answer has no sound".into()));
            }
            Service::Xai => (
                "/v1/tts".to_owned(),
                json!({
                    "text": text, "voice_id": voice, "language": language.code(),
                    "output_format": { "codec": "pcm", "sample_rate": RATE },
                }),
            ),
            Service::ElevenLabs => (
                format!("/v1/text-to-speech/{voice}?output_format=pcm_{RATE}"),
                json!({ "text": text, "model_id": "eleven_flash_v2_5", "language_code": language.code() }),
            ),
        };
        let sound = self.ask(&path, Body::Json(body), SAYS, &|| false)?;
        if sound.len() < 2 {
            return Err(Trouble::Other("the answer has no sound".into()));
        }
        Ok(Sound {
            samples: (sound.chunks_exact(2))
                .map(|b| f32::from(i16::from_le_bytes([b[0], b[1]])) / 32768.)
                .collect(),
            rate: RATE,
        })
    }
}

/// A voice's name goes into an address: nothing there that means something else.
fn plain(id: &str) -> bool {
    (1..=80).contains(&id.len())
        && (id.chars()).all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

/// What Gemini gave of one kind.
fn given(said: &Value, kind: &str, field: &str) -> Vec<String> {
    (said["steps"].as_array().into_iter().flatten())
        .filter(|step| step["type"] == "model_output")
        .flat_map(|step| step["content"].as_array().into_iter().flatten())
        .filter(|part| part["type"] == kind)
        .filter_map(|part| part[field].as_str().map(str::to_owned))
        .collect()
}

/// 16-bit mono.
fn wave(sound: &[f32], rate: u32) -> Vec<u8> {
    let size = (sound.len() * 2) as u32;
    let mut out = Vec::with_capacity(44 + sound.len() * 2);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(36 + size).to_le_bytes());
    out.extend_from_slice(b"WAVEfmt \x10\0\0\0\x01\0\x01\0");
    out.extend_from_slice(&rate.to_le_bytes());
    out.extend_from_slice(&(rate * 2).to_le_bytes());
    out.extend_from_slice(b"\x02\0\x10\0data");
    out.extend_from_slice(&size.to_le_bytes());
    for sample in sound {
        out.extend_from_slice(&((sample.clamp(-1., 1.) * 32767.) as i16).to_le_bytes());
    }
    out
}

/// The recording comes last: xAI ignores what follows it.
fn form(fields: &[(&'static str, String)], wave: &[u8]) -> (String, Vec<u8>) {
    // Nothing the person says or chooses can hold it: fields are fixed words and language codes, and the rest is sound.
    const EDGE: &str = "helm-8f1d3c5a7b9e2046";
    let mut out = Vec::with_capacity(wave.len() + 600);
    for (name, value) in fields {
        out.extend_from_slice(
            format!(
                "--{EDGE}\r\nContent-Disposition: form-data; name=\"{name}\"\r\n\r\n{value}\r\n"
            )
            .as_bytes(),
        );
    }
    out.extend_from_slice(
        format!(
            "--{EDGE}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"voice.wav\"\r\nContent-Type: audio/wav\r\n\r\n"
        )
        .as_bytes(),
    );
    out.extend_from_slice(wave);
    out.extend_from_slice(format!("\r\n--{EDGE}--\r\n").as_bytes());
    (format!("multipart/form-data; boundary={EDGE}"), out)
}

/// https://ai.google.dev/gemini-api/docs/speech-generation#prebuilt-voices
const GEMINI_VOICES: &[&str] = &[
    "Achernar",
    "Achird",
    "Algenib",
    "Algieba",
    "Alnilam",
    "Aoede",
    "Autonoe",
    "Callirrhoe",
    "Charon",
    "Despina",
    "Enceladus",
    "Erinome",
    "Fenrir",
    "Gacrux",
    "Iapetus",
    "Kore",
    "Laomedeia",
    "Leda",
    "Orus",
    "Puck",
    "Pulcherrima",
    "Rasalgethi",
    "Sadachbia",
    "Sadaltager",
    "Schedar",
    "Sulafat",
    "Umbriel",
    "Vindemiatrix",
    "Zephyr",
    "Zubenelgenubi",
];

/// Who listens in place of the models of this computer.
pub(crate) struct Ear(Mutex<Listening>);
struct Listening {
    account: Option<Account>,
    /// It failed: the computer listens by itself until then.
    rests: Option<Instant>,
    /// What the person hasn't been told yet.
    failed: Option<Service>,
}
/// Long enough not to make every sentence wait for a service that doesn't answer.
const REST: Duration = Duration::from_secs(120);

impl Ear {
    pub(crate) const fn new() -> Self {
        Self(Mutex::new(Listening {
            account: None,
            rests: None,
            failed: None,
        }))
    }
    fn now(&self) -> MutexGuard<'_, Listening> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
    /// Whether this changed anything.
    pub(crate) fn give(&self, account: Option<Account>) -> bool {
        let mut now = self.now();
        let new = now.account != account;
        if new {
            *now = Listening {
                account,
                rests: None,
                failed: None,
            };
        }
        new
    }
    /// The one to ask now.
    pub(crate) fn listener(&self) -> Option<Account> {
        let mut now = self.now();
        if now.rests.is_some_and(|until| Instant::now() < until) {
            return None;
        }
        now.rests = None;
        now.account.clone()
    }
    /// It didn't answer, and the computer listens instead.
    pub(crate) fn gave_way(&self, account: &Account) {
        let mut now = self.now();
        if now.account.as_ref() == Some(account) {
            now.rests = Some(Instant::now() + REST);
            now.failed = Some(account.service);
        }
    }
    pub(crate) fn stopped(&self) -> Option<Service> {
        self.now().failed.take()
    }
}

pub(crate) static EAR: Ear = Ear::new();

/// Chooses the service that listens, for dictation and for calls. None leaves it to this computer.
pub fn listen_with(account: Option<Account>) {
    let away = account.is_some();
    if EAR.give(account) && away {
        // The model of this computer would hold its memory for nothing.
        crate::unload_all();
    }
}

/// A service was chosen to listen.
pub fn listens() -> bool {
    EAR.now().account.is_some()
}

/// The service that stopped listening since the last time this was asked, for Nemo to say so once.
pub fn stopped_listening() -> Option<Service> {
    EAR.stopped()
}

impl Account {
    pub fn explain(&self, trouble: &Trouble) -> String {
        trouble.says(self.service)
    }
}

/// Who speaks in place of the voices of this computer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Guest {
    pub account: Account,
    pub voice: String,
}

/// What Nemo says when a service leaves them.
pub fn farewell(service: Service, listening: bool, language: Language) -> String {
    let name = service.name();
    match (language, listening) {
        (Language::French, true) => {
            format!("{name} n'écoute plus. J'écoute avec ton ordinateur en attendant.")
        }
        (Language::French, false) => {
            format!("{name} ne répond plus. Je continue avec la voix de ton ordinateur.")
        }
        (Language::English, true) => {
            format!("{name} stopped listening. I'm listening with your computer for now.")
        }
        (Language::English, false) => {
            format!("{name} stopped answering. I'll go on with your computer's voice.")
        }
    }
}

/// The guest while they answer, the voice of this computer when they don't.
pub(crate) struct Voices<S> {
    guest: Option<Guest>,
    here: S,
    /// The guest failed: they aren't asked again until then.
    rests: Option<Instant>,
    told: bool,
}
impl<S> Voices<S> {
    pub(crate) fn new(guest: Option<Guest>, here: S) -> Self {
        Self {
            guest,
            here,
            rests: None,
            told: false,
        }
    }
}
/// A voice of this computer, which may not have been downloaded.
pub(crate) trait Here: Synth {
    fn there(&self, language: Language) -> bool;
}
impl<S: Here> Synth for Voices<S> {
    fn warm(&mut self, language: Language) {
        if self.guest.is_none() {
            self.here.warm(language);
        }
    }
    fn say(&mut self, sentence: &str, language: Language) -> anyhow::Result<Sound> {
        let here = self.here.there(language);
        let Some(guest) = &self.guest else {
            return self.here.say(sentence, language);
        };
        if here && self.rests.is_some_and(|until| Instant::now() < until) {
            return self.here.say(sentence, language);
        }
        match guest.account.say(sentence, language, &guest.voice) {
            Ok(sound) => {
                self.rests = None;
                Ok(sound)
            }
            Err(trouble) if !here => Err(anyhow::anyhow!(guest.account.explain(&trouble))),
            Err(_) => {
                self.rests = Some(Instant::now() + REST);
                // Once is enough.
                if std::mem::replace(&mut self.told, true) {
                    return self.here.say(sentence, language);
                }
                let first = farewell(guest.account.service, false, language);
                self.here.say(&format!("{first} {sentence}"), language)
            }
        }
    }
}

#[cfg(test)]
#[path = "cloud_tests.rs"]
mod tests;
