//! Saying an answer aloud: cut into sentences while it is being written, each made into sound by Piper (a program of
//! its own, kept running) and played. Everything happens on this machine.

use std::{
    collections::{HashMap, VecDeque},
    io::{BufReader, Read, Write},
    path::{Path, PathBuf},
    process::{Child, ChildStdin, ChildStdout, Stdio},
    sync::{
        Arc, Mutex, MutexGuard, PoisonError,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    time::Duration,
};

pub use anyhow::Result;
use anyhow::{Context, bail, ensure};
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use serde_json::json;

use crate::{
    Manifest,
    cloud::{Guest, Here, Voices},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Deserialize)]
pub enum Language {
    #[serde(rename = "fr")]
    French,
    #[serde(rename = "en")]
    English,
}

impl Language {
    pub const ALL: [Self; 2] = [Self::French, Self::English];
    pub fn code(self) -> &'static str {
        match self {
            Self::French => "fr",
            Self::English => "en",
        }
    }
    pub fn of_code(code: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|l| l.code() == code)
    }
}

/// Someone Nemo can speak as.
#[derive(Debug, Clone, serde::Deserialize)]
pub struct Voice {
    pub id: String,
    pub name: String,
    pub language: Language,
    /// The one of `Catalogue::recordings` it speaks from: two voices can share it.
    pub recording: String,
    pub speaker: Option<u32>,
    /// "low" or "high".
    pub manner: String,
    pub accent: Option<String>,
    /// Who spoke, and whose recordings it was made from.
    pub by: String,
}

/// Every voice, and what each needs on this computer. Each `Manifest` is kept in a folder of its name.
#[derive(serde::Deserialize)]
pub struct Catalogue {
    program: Manifest,
    recordings: Vec<Manifest>,
    pub voices: Vec<Voice>,
}

pub fn catalogue() -> &'static Catalogue {
    static ALL: std::sync::LazyLock<Catalogue> = std::sync::LazyLock::new(|| {
        let mut all: Catalogue =
            serde_json::from_str(include_str!("../voices.json")).expect("pinned voices");
        let here = format!("{}-{}", std::env::consts::OS, std::env::consts::ARCH);
        all.program.files.retain(|f| f.on.as_ref() == Some(&here));
        all
    });
    &ALL
}

impl Catalogue {
    /// Whether Piper is made for this system.
    pub fn supported(&self) -> bool {
        !self.program.files.is_empty()
    }
    pub fn voice(&self, id: &str) -> Option<&Voice> {
        self.voices.iter().find(|v| v.id == id)
    }
    fn recording(&self, voice: &Voice) -> &Manifest {
        (self.recordings.iter())
            .find(|r| r.id == voice.recording)
            .expect("a voice's recording is pinned with it")
    }
    pub fn license(&self, voice: &Voice) -> &str {
        &self.recording(voice).license
    }
    /// What these voices need, each thing once.
    fn needs<'a>(&'a self, voices: &[&'a Voice]) -> Vec<&'a Manifest> {
        let mut needs = vec![&self.program];
        for voice in voices {
            let recording = self.recording(voice);
            if !needs.iter().any(|n| n.id == recording.id) {
                needs.push(recording);
            }
        }
        needs
    }
    pub fn installed(&self, root: &Path, voice: &Voice) -> bool {
        self.supported() && (self.needs(&[voice]).iter()).all(|need| ready(root, need))
    }
    /// What is left to download for these voices.
    pub fn missing(&self, root: &Path, voices: &[&Voice]) -> u64 {
        (self.needs(voices).iter())
            .filter(|need| !ready(root, need))
            .map(|need| need.size())
            .sum()
    }
    pub fn size(&self, voices: &[&Voice]) -> u64 {
        self.needs(voices).iter().map(|need| need.size()).sum()
    }

    /// `progress` counts what these voices still missed.
    pub fn download(
        &self,
        root: &Path,
        voices: &[&Voice],
        cancel: &AtomicBool,
        progress: impl Fn(u64),
    ) -> Result<()> {
        ensure!(
            self.supported(),
            "Nemo's voice isn't made for this system yet"
        );
        let mut before = 0;
        for need in self.needs(voices) {
            if ready(root, need) {
                continue;
            }
            let dir = root.join(&need.id);
            need.download(&dir, cancel, |bytes| progress(before + bytes))?;
            if need.id == self.program.id {
                unpack(need, &dir)?;
            } else {
                let path = dir.join(SETTINGS);
                std::fs::write(&path, readable(&std::fs::read(&path)?)?)?;
            }
            std::fs::write(dir.join("ready"), need.marker())?;
            before += need.size();
        }
        // Both voices of Nemo's first days were kept as one.
        let _ = std::fs::remove_dir_all(root.join("nemo-voice-1"));
        Ok(())
    }

    /// The folder this voice alone needs, unless one of `kept` speaks from it too.
    pub fn folder(&self, root: &Path, voice: &Voice, kept: &[&Voice]) -> Option<PathBuf> {
        (kept.iter().all(|k| k.recording != voice.recording)).then(|| root.join(&voice.recording))
    }
}

const PROGRAM: &str = if cfg!(windows) { "piper.exe" } else { "piper" };
const MODEL: &str = "voice.onnx";
const SETTINGS: &str = "voice.onnx.json";

fn ready(root: &Path, need: &Manifest) -> bool {
    let dir = root.join(&need.id);
    let there = if need.files.iter().any(|f| f.on.is_some()) {
        dir.join("piper").join(PROGRAM).is_file()
    } else {
        need.files.iter().all(|f| dir.join(&f.name).is_file())
    };
    there && std::fs::read_to_string(dir.join("ready")).is_ok_and(|r| r == need.marker())
}

fn unpack(program: &Manifest, dir: &Path) -> Result<()> {
    let packed = program.files.first().context("Piper is missing")?;
    let archive = dir.join(&packed.name);
    let _ = std::fs::remove_dir_all(dir.join("piper"));
    let file = std::fs::File::open(&archive)?;
    if packed.name.ends_with(".zip") {
        zip::ZipArchive::new(file)?.extract(dir)?;
    } else {
        tar::Archive::new(flate2::read::GzDecoder::new(file)).unpack(dir)?;
    }
    let _ = std::fs::remove_file(archive);
    Ok(())
}

/// Nemo's greeting in this voice, to hear it before it is downloaded.
pub fn sample(voice: &Voice) -> Option<Sound> {
    macro_rules! samples {
        ($($id:literal)*) => {
            match voice.id.as_str() {
                $($id => &include_bytes!(concat!("../samples/", $id, ".wav"))[..],)*
                _ => return None,
            }
        };
    }
    let mut wave =
        samples!("pierre" "jessica" "siwis" "john" "joe" "norman" "bryce" "kristin" "cori" "alba");
    read_wave(&mut wave).ok()
}

/// The two voices Nemo speaks with.
#[derive(Debug, Clone)]
pub struct Cast {
    pub french: Voice,
    pub english: Voice,
    /// Speaks instead of them, from a service the person has a key for.
    pub guest: Option<Guest>,
}

impl Cast {
    /// The voices of these names, or the first one of a language when it has none of that name.
    pub fn of(french: &str, english: &str) -> Self {
        let find = |id: &str, language: Language| {
            let all = &catalogue().voices;
            (all.iter().find(|v| v.id == id && v.language == language))
                .or_else(|| all.iter().find(|v| v.language == language))
                .expect("a voice for each language")
                .clone()
        };
        Self {
            french: find(french, Language::French),
            english: find(english, Language::English),
            guest: None,
        }
    }
    pub fn voice(&self, language: Language) -> &Voice {
        match language {
            Language::French => &self.french,
            Language::English => &self.english,
        }
    }
}

/// A voice's settings without the sounds written with two signs, which this Piper refuses to load. French has none.
fn readable(settings: &[u8]) -> Result<Vec<u8>> {
    let mut settings: serde_json::Value = serde_json::from_slice(settings)?;
    if let Some(sounds) = settings["phoneme_id_map"].as_object_mut() {
        sounds.retain(|sound, _| sound.chars().count() == 1);
    }
    Ok(serde_json::to_vec(&settings)?)
}

/// Cuts an answer into sentences as it is written.
#[derive(Default)]
pub struct Sentences {
    taken: usize,
    in_code: bool,
}

impl Sentences {
    /// What can be said now of `text`, the answer so far. `whole` when nothing more will come.
    pub fn take(&mut self, text: &str, whole: bool) -> Vec<String> {
        let mut out = Vec::new();
        while let Some(rest) = text.get(self.taken..).filter(|rest| !rest.is_empty()) {
            let end = match if self.in_code {
                rest.find('\n').map(|at| at + 1)
            } else {
                sentence_end(rest)
            } {
                Some(end) => end,
                None if whole => rest.len(),
                None => break,
            };
            let piece = &rest[..end];
            self.taken += end;
            if piece.trim_start().starts_with("```") {
                // A block of code opens and closes on a line of its own.
                self.in_code = !self.in_code;
                continue;
            }
            if self.in_code {
                continue;
            }
            let words = spoken(piece);
            if words.chars().any(char::is_alphanumeric) {
                out.push(words);
            }
        }
        out
    }
}

/// Where the first sentence of `text` ends, once what follows shows that it does.
fn sentence_end(text: &str) -> Option<usize> {
    let mut chars = text.char_indices().peekable();
    let fence = text.trim_start().starts_with("```");
    while let Some((at, c)) = chars.next() {
        if c == '\n' {
            return Some(at + 1);
        }
        if fence || !matches!(c, '.' | '!' | '?' | '…') {
            continue;
        }
        let mut end = at + c.len_utf8();
        while let Some(&(next, close)) = chars.peek() {
            if !matches!(
                close,
                '.' | '!' | '?' | '…' | '"' | '»' | '”' | ')' | '*' | '_'
            ) {
                break;
            }
            end = next + close.len_utf8();
            chars.next();
        }
        // What is quoted belongs to the sentence that quotes it.
        if text[..end].matches('«').count() > text[..end].matches('»').count() {
            continue;
        }
        let followed = text[end..].chars().next().is_some_and(char::is_whitespace);
        if followed && !(c == '.' && shortened(&text[..at])) {
            return Some(end);
        }
    }
    None
}

/// Whether the full stop after `before` belongs to a word ("M. Martin", "1. First") rather than ends a sentence.
fn shortened(before: &str) -> bool {
    let word = before
        .rsplit(|c: char| c.is_whitespace() || c == '(')
        .next()
        .unwrap_or_default();
    let listed = before.trim_start() == word && word.chars().all(|c| c.is_ascii_digit());
    listed
        || word.chars().count() == 1 && word.chars().all(char::is_alphabetic)
        || matches!(
            word,
            "Mr" | "Mrs" | "Dr" | "vs" | "e.g" | "i.e" | "p.ex" | "ex"
        )
}

/// `text` as it is read aloud: without the signs that lay it out.
fn spoken(text: &str) -> String {
    let mut line = text.trim();
    line = line.trim_start_matches(['#', '>', ' ']);
    for bullet in ["- ", "* ", "+ "] {
        line = line.strip_prefix(bullet).unwrap_or(line);
    }
    let mut out = String::new();
    let mut rest = line;
    while let Some(c) = rest.chars().next() {
        // [words](address) says the words.
        if c == '['
            && let Some((words, after)) = rest[1..].split_once("](")
            && let Some((_, after)) = after.split_once(')')
        {
            out.push_str(&spoken(words));
            rest = after;
            continue;
        }
        if rest.starts_with("http://") || rest.starts_with("https://") {
            rest = &rest[rest.find(char::is_whitespace).unwrap_or(rest.len())..];
            continue;
        }
        match c {
            '*' | '`' | '~' => {}
            '|' => out.push(','),
            '_' | '\n' | '\r' | '\t' => out.push(' '),
            c => out.push(c),
        }
        rest = &rest[c.len_utf8()..];
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// The one of Nemo's languages this computer is set to.
pub fn system_language() -> Language {
    match sys_locale::get_locale() {
        Some(locale) if locale.to_lowercase().starts_with("fr") => Language::French,
        _ => Language::English,
    }
}

/// The language `text` is in, or `before` when nothing tells.
pub fn language_of(text: &str, before: Language) -> Language {
    const FRENCH: &[&str] = &[
        "le", "la", "les", "un", "une", "des", "du", "et", "est", "je", "tu", "il", "elle", "on",
        "pas", "que", "qui", "dans", "pour", "sur", "avec", "ça", "ton", "ta", "tes", "mon", "ce",
        "cette", "oui", "voilà", "fini", "prêt",
    ];
    const ENGLISH: &[&str] = &[
        "the", "a", "an", "and", "is", "are", "i", "you", "it", "of", "to", "in", "with", "that",
        "this", "your", "my", "not", "for", "done", "yes", "ready", "both", "there", "i'm", "i've",
        "it's", "aye",
    ];
    let (mut french, mut english) = (0, 0);
    for word in text
        .to_lowercase()
        .replace('’', "'")
        .split(|c: char| !(c.is_alphabetic() || c == '\''))
    {
        french += usize::from(FRENCH.contains(&word));
        french += usize::from(
            ["l'", "d'", "j'", "c'", "n'", "s'", "t'", "qu'"]
                .iter()
                .any(|start| word.starts_with(start)),
        );
        french += usize::from(word.contains(['é', 'è', 'ê', 'à', 'ç', 'ù', 'î', 'ô', 'û', 'œ']));
        english += usize::from(ENGLISH.contains(&word));
    }
    match french.cmp(&english) {
        std::cmp::Ordering::Greater => Language::French,
        std::cmp::Ordering::Less => Language::English,
        std::cmp::Ordering::Equal => before,
    }
}

/// One channel of sound.
#[derive(Debug, Clone, PartialEq)]
pub struct Sound {
    pub samples: Vec<f32>,
    pub rate: u32,
}

/// Makes sentences into sound.
pub trait Synth {
    fn say(&mut self, sentence: &str, language: Language) -> Result<Sound>;
    /// Gets ready for the first sentence, which would wait for it otherwise.
    fn warm(&mut self, _language: Language) {}
}

/// Where sound goes.
pub trait Output {
    /// Returns once it was heard, or as soon as `stopped`.
    fn play(&mut self, sound: &Sound, stopped: &dyn Fn() -> bool) -> Result<()>;
    /// Nothing to play for a while.
    fn rest(&mut self) {}
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum State {
    #[default]
    Quiet,
    /// The first sentence is being made.
    Preparing,
    Speaking,
    Failed(String),
}

#[derive(Default)]
struct Now {
    /// Grows at each stop: what was asked before it is dropped.
    turn: u64,
    left: usize,
    state: State,
}

struct Shared {
    now: Mutex<Now>,
    changed: Box<dyn Fn() + Send + Sync>,
}

impl Shared {
    fn now(&self) -> MutexGuard<'_, Now> {
        self.now.lock().unwrap_or_else(PoisonError::into_inner)
    }
    fn current(&self, turn: u64) -> bool {
        self.now().turn == turn
    }
    fn set(&self, turn: u64, change: impl FnOnce(&mut Now)) {
        {
            let mut now = self.now();
            if now.turn != turn {
                return;
            }
            change(&mut now);
        }
        (self.changed)();
    }
    fn fail(&self, turn: u64, error: &anyhow::Error) {
        self.set(turn, |now| {
            now.turn += 1;
            now.left = 0;
            now.state = State::Failed(error.to_string());
        });
    }
}

struct Said {
    turn: u64,
    what: What,
    language: Language,
}

enum What {
    /// Get ready.
    Warm,
    Sentence(String),
    /// Made already.
    Sound(Sound),
}

/// Says sentences in the order given, the next one being made while one plays.
pub struct Speaker {
    said: mpsc::Sender<Said>,
    shared: Arc<Shared>,
}

/// Unused for this long, Piper is closed and gives its memory back.
const KEPT: Duration = Duration::from_secs(300);
const REST: Duration = Duration::from_secs(2);

impl Speaker {
    /// Speaks with the voices in `root` through the system's speakers. `changed` is called from another thread whenever
    /// the state did.
    pub fn new(root: PathBuf, cast: Cast, changed: impl Fn() + Send + Sync + 'static) -> Self {
        Self::with(
            move || Voices::new(cast.guest.clone(), Piper::new(root.clone(), cast.clone())),
            Loudspeaker::default,
            changed,
        )
    }

    pub fn with<S: Synth, O: Output>(
        synth: impl Fn() -> S + Send + 'static,
        output: impl FnOnce() -> O + Send + 'static,
        changed: impl Fn() + Send + Sync + 'static,
    ) -> Self {
        let shared = Arc::new(Shared {
            now: Mutex::default(),
            changed: Box::new(changed),
        });
        let (said, sentences) = mpsc::channel::<Said>();
        // One sentence ready ahead is enough, and little is lost when stopped.
        let (made, sounds) = mpsc::sync_channel::<(u64, Sound)>(1);
        let mine = shared.clone();
        std::thread::spawn(move || {
            let mut voice: Option<S> = None;
            loop {
                let said = match sentences.recv_timeout(KEPT) {
                    Ok(said) => said,
                    Err(mpsc::RecvTimeoutError::Timeout) => {
                        voice = None;
                        continue;
                    }
                    Err(mpsc::RecvTimeoutError::Disconnected) => return,
                };
                if matches!(said.what, What::Warm) {
                    voice.get_or_insert_with(&synth).warm(said.language);
                    continue;
                }
                if !mine.current(said.turn) {
                    continue;
                }
                let sound = match said.what {
                    What::Sound(sound) => Ok(sound),
                    What::Sentence(sentence) => voice
                        .get_or_insert_with(&synth)
                        .say(&sentence, said.language),
                    What::Warm => continue,
                };
                match sound {
                    Ok(sound) => {
                        if made.send((said.turn, sound)).is_err() {
                            return;
                        }
                    }
                    Err(error) => mine.fail(said.turn, &error),
                }
            }
        });
        let mine = shared.clone();
        std::thread::spawn(move || {
            let mut output = output();
            loop {
                let (turn, sound) = match sounds.recv_timeout(REST) {
                    Ok(next) => next,
                    Err(mpsc::RecvTimeoutError::Timeout) => {
                        output.rest();
                        continue;
                    }
                    Err(mpsc::RecvTimeoutError::Disconnected) => return,
                };
                if !mine.current(turn) {
                    continue;
                }
                mine.set(turn, |now| now.state = State::Speaking);
                match output.play(&sound, &|| !mine.current(turn)) {
                    Ok(()) => mine.set(turn, |now| {
                        now.left -= 1;
                        if now.left == 0 {
                            now.state = State::Quiet;
                        }
                    }),
                    Err(error) => mine.fail(turn, &error),
                }
            }
        });
        Self { said, shared }
    }

    pub fn say(&self, sentence: String, language: Language) {
        self.add(What::Sentence(sentence), language);
    }

    /// Plays what was made already.
    pub fn play(&self, sound: Sound) {
        self.add(What::Sound(sound), Language::English);
    }

    fn add(&self, what: What, language: Language) {
        let turn = {
            let mut now = self.shared.now();
            now.left += 1;
            if now.state != State::Speaking {
                now.state = State::Preparing;
            }
            now.turn
        };
        let _ = self.said.send(Said {
            turn,
            what,
            language,
        });
        (self.shared.changed)();
    }

    /// The person is speaking: the voice is started for the answer.
    pub fn warm(&self, language: Language) {
        let _ = self.said.send(Said {
            turn: 0,
            what: What::Warm,
            language,
        });
    }

    /// Silent at once, and what was still to say is forgotten.
    pub fn stop(&self) {
        {
            let mut now = self.shared.now();
            now.turn += 1;
            now.left = 0;
            now.state = State::Quiet;
        }
        (self.shared.changed)();
    }

    pub fn state(&self) -> State {
        self.shared.now().state.clone()
    }
}

impl Drop for Speaker {
    fn drop(&mut self) {
        self.shared.now().turn += 1;
    }
}

/// Piper, one process for each language spoken so far.
pub struct Piper {
    root: PathBuf,
    cast: Cast,
    running: HashMap<Language, Running>,
}

struct Running {
    child: Child,
    asked: ChildStdin,
    sound: BufReader<ChildStdout>,
}

impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

impl Piper {
    pub fn new(root: PathBuf, cast: Cast) -> Self {
        Self {
            root,
            cast,
            running: HashMap::new(),
        }
    }

    fn start(&self, language: Language) -> Result<Running> {
        let voice = self.cast.voice(language);
        ensure!(
            self.there(language),
            "{}, one of Nemo's voices, isn't on this computer. Download it in Settings.",
            voice.name
        );
        // Names inside its own folder: Piper on Windows can't open a path with an accent in it.
        let mut command = std::process::Command::new(
            (self.root.join(&catalogue().program.id))
                .join("piper")
                .join(PROGRAM),
        );
        command
            .current_dir(self.root.join(&voice.recording))
            .args(["--quiet", "--json-input", "--output_file", "-"])
            .args(["--model", MODEL]);
        if let Some(speaker) = voice.speaker {
            command.args(["--speaker", &speaker.to_string()]);
        }
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            command.creation_flags(CREATE_NO_WINDOW);
        }
        let mut child = command
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .context("Nemo's voice couldn't start")?;
        let asked = child.stdin.take().context("Nemo's voice couldn't start")?;
        let sound = BufReader::new(child.stdout.take().context("Nemo's voice couldn't start")?);
        Ok(Running {
            child,
            asked,
            sound,
        })
    }

    fn ask(&mut self, sentence: &str, language: Language) -> Result<Sound> {
        if !self.running.contains_key(&language) {
            let started = self.start(language)?;
            self.running.insert(language, started);
        }
        let running = self
            .running
            .get_mut(&language)
            .context("Nemo's voice couldn't start")?;
        writeln!(running.asked, "{}", json!({ "text": sentence }))?;
        running.asked.flush()?;
        read_wave(&mut running.sound)
    }
}

impl Here for Piper {
    fn there(&self, language: Language) -> bool {
        catalogue().installed(&self.root, self.cast.voice(language))
    }
}
impl Synth for Piper {
    fn warm(&mut self, language: Language) {
        if !self.running.contains_key(&language) && self.ask("Oui.", language).is_err() {
            self.running.remove(&language);
        }
    }
    fn say(&mut self, sentence: &str, language: Language) -> Result<Sound> {
        let first = self.ask(sentence, language);
        if first.is_ok() || !self.there(language) {
            return first;
        }
        // It may have been closed from outside since the last sentence.
        self.running.remove(&language);
        self.ask(sentence, language)
            .inspect_err(|_| {
                self.running.remove(&language);
            })
            .context("Nemo's voice stopped")
    }
}

/// One wave file of 16-bit mono, as Piper writes one after the other.
pub(crate) fn read_wave(from: &mut impl Read) -> Result<Sound> {
    let mut head = [0; 44];
    from.read_exact(&mut head)?;
    let number =
        |at: usize| u32::from_le_bytes([head[at], head[at + 1], head[at + 2], head[at + 3]]);
    if &head[..4] != b"RIFF" || &head[36..40] != b"data" {
        bail!("Nemo's voice gave something else than sound")
    }
    let (rate, size) = (number(24), number(40) as usize);
    // Ten minutes: a sentence never comes near.
    ensure!(
        (8_000..=96_000).contains(&rate) && size <= rate as usize * 2 * 600,
        "Nemo's voice gave something else than sound"
    );
    let mut bytes = vec![0; size];
    from.read_exact(&mut bytes)?;
    let samples = bytes
        .chunks_exact(2)
        .map(|b| f32::from(i16::from_le_bytes([b[0], b[1]])) / 32768.)
        .collect();
    Ok(Sound { samples, rate })
}

/// What the speakers are playing, whichever window plays it: a call takes it out of what its microphone hears.
#[derive(Default)]
pub(crate) struct Played {
    /// A call is listening: the sound is kept for it, and the speakers stay open.
    wanted: AtomicBool,
    /// Nemo holds their breath: someone may be speaking over them.
    pub(crate) paused: AtomicBool,
    sound: Mutex<(u32, Vec<f32>)>,
}

pub(crate) static PLAYED: Played = Played {
    wanted: AtomicBool::new(false),
    paused: AtomicBool::new(false),
    sound: Mutex::new((0, Vec::new())),
};

impl Played {
    pub(crate) fn want(&self, wanted: bool) {
        self.wanted.store(wanted, Ordering::Release);
        self.paused.store(false, Ordering::Release);
        self.take();
    }
    pub(crate) fn take(&self) -> (u32, Vec<f32>) {
        let mut sound = self.sound.lock().unwrap_or_else(PoisonError::into_inner);
        (sound.0, std::mem::take(&mut sound.1))
    }
    pub(crate) fn add(&self, rate: u32, samples: impl Iterator<Item = f32>) {
        if self.wanted.load(Ordering::Acquire) {
            let mut sound = self.sound.lock().unwrap_or_else(PoisonError::into_inner);
            sound.0 = rate;
            sound.1.extend(samples);
        }
    }
}

/// The system's speakers.
#[derive(Default)]
pub struct Loudspeaker {
    open: Option<Open>,
}

struct Open {
    _stream: cpal::Stream,
    rate: u32,
    waiting: Arc<Mutex<VecDeque<f32>>>,
    failed: Arc<AtomicBool>,
}

impl Open {
    fn new() -> Result<Self> {
        let device = cpal::default_host()
            .default_output_device()
            .context("No speakers available")?;
        let config = device
            .default_output_config()
            .context("No speakers available")?;
        let (rate, channels) = (config.sample_rate(), usize::from(config.channels()));
        ensure!(channels > 0, "Unsupported speakers");
        let waiting = Arc::new(Mutex::new(VecDeque::<f32>::new()));
        let failed = Arc::new(AtomicBool::new(false));
        macro_rules! stream {
            ($sample:ty) => {{
                let (waiting, failed) = (waiting.clone(), failed.clone());
                let mut now = Vec::new();
                device.build_output_stream(
                    &config.config(),
                    move |out: &mut [$sample], _| {
                        let mut waiting = waiting.lock().unwrap_or_else(PoisonError::into_inner);
                        let paused = PLAYED.paused.load(Ordering::Acquire);
                        now.clear();
                        for frame in out.chunks_mut(channels) {
                            let next = if paused { None } else { waiting.pop_front() };
                            now.push(next.unwrap_or(0.));
                            frame.fill(cpal::Sample::from_sample(next.unwrap_or(0.)));
                        }
                        drop(waiting);
                        PLAYED.add(rate, now.drain(..));
                    },
                    move |_| failed.store(true, Ordering::Release),
                    None,
                )?
            }};
        }
        let stream = match config.sample_format() {
            cpal::SampleFormat::F32 => stream!(f32),
            cpal::SampleFormat::F64 => stream!(f64),
            cpal::SampleFormat::I8 => stream!(i8),
            cpal::SampleFormat::I16 => stream!(i16),
            cpal::SampleFormat::I24 => stream!(cpal::I24),
            cpal::SampleFormat::I32 => stream!(i32),
            cpal::SampleFormat::U8 => stream!(u8),
            cpal::SampleFormat::U16 => stream!(u16),
            cpal::SampleFormat::U32 => stream!(u32),
            _ => bail!("Unsupported speakers"),
        };
        stream.play()?;
        Ok(Self {
            _stream: stream,
            rate,
            waiting,
            failed,
        })
    }
    fn waiting(&self) -> MutexGuard<'_, VecDeque<f32>> {
        self.waiting.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl Output for Loudspeaker {
    fn play(&mut self, sound: &Sound, stopped: &dyn Fn() -> bool) -> Result<()> {
        // The speakers may have changed since the last sentence.
        if self
            .open
            .as_ref()
            .is_some_and(|open| open.failed.load(Ordering::Acquire))
        {
            self.open = None;
        }
        if self.open.is_none() {
            self.open = Some(Open::new()?);
        }
        let open = self.open.as_ref().context("No speakers available")?;
        open.waiting().extend(crate::resample::convert(
            sound.samples.clone(),
            sound.rate,
            open.rate,
        )?);
        while !open.waiting().is_empty() {
            if stopped() {
                open.waiting().clear();
                return Ok(());
            }
            if open.failed.load(Ordering::Acquire) {
                self.open = None;
                bail!("The speakers were disconnected")
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        Ok(())
    }
    fn rest(&mut self) {
        if !PLAYED.wanted.load(Ordering::Acquire) {
            self.open = None;
        }
    }
}

#[cfg(test)]
#[path = "speaking_tests.rs"]
mod tests;
