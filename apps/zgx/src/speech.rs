//! Nemo's voice (zeron_voice::speaking) for the interface: `speech.call` downloads it and says an answer as it is written.

use std::{
    cell::RefCell,
    path::PathBuf,
    rc::Rc,
    sync::Arc,
    time::Duration,
};

use serde_json::{Value as Json, json};
use zeron_voice::speaking::{self, Language, Sentences, Speaker, State};
use zgx::task::LatestSender;
use zgx_desktop::WindowContext;
use zgx_script::{ScriptHost, Shared, Value};

use crate::fetching::{Fetching, Slot};
use crate::plugins::{json_value, off_thread, value_json};

/// The answer being said.
struct Answer {
    id: String,
    sentences: Sentences,
    language: Language,
}

static DOWNLOAD: Slot = Slot::new();

struct Service {
    dir: Option<PathBuf>,
    /// Made at the first word.
    speaker: Option<Speaker>,
    speak: Box<dyn Fn(PathBuf) -> Speaker>,
    answer: Option<Answer>,
    /// How many times the person was told to wait, for the words to change.
    waits: usize,
    download: Option<Arc<Fetching>>,
    fetched: Json,
}

/// In French and in English.
const WAITS: &[(&str, &str)] = &[
    ("Un instant.", "One moment."),
    ("Je regarde.", "Let me look."),
    ("Voyons voir.", "Let me see."),
];

/// In French and in English.
const GREETING: (&str, &str) =
    ("Salut, moi c'est Nemo. On construit quoi ?", "Hi, I'm Nemo. What are we building?");

impl Service {
    fn new(dir: Option<PathBuf>, speak: impl Fn(PathBuf) -> Speaker + 'static) -> Self {
        Self {
            dir,
            speaker: None,
            speak: Box::new(speak),
            answer: None,
            waits: 0,
            download: None,
            fetched: json!({ "phase": "idle" }),
        }
    }

    fn dir(&self) -> Result<PathBuf, String> {
        self.dir
            .clone()
            .ok_or_else(|| "Helm's data folder isn't known".into())
    }

    fn status(&self) -> Result<Json, String> {
        let dir = self.dir()?;
        let voice = speaking::voice();
        Ok(json!({
            "supported": voice.is_some(),
            "installed": speaking::installed(&dir),
            "size": voice.map_or(0, |voice| voice.size()),
            "credit": speaking::CREDIT,
        }))
    }

    fn start_download(&mut self, wake: LatestSender<()>) -> Result<(), String> {
        let dir = self.dir()?;
        let total = speaking::voice()
            .ok_or("Nemo's voice isn't made for this system yet")?
            .size();
        let job = DOWNLOAD
            .start(
                json!({ "phase": "downloading", "bytes": 0, "total": total }),
                move |cancel, progress| {
                    speaking::download(&dir, cancel, progress).map_err(|error| error.to_string())
                },
                move || {
                    wake.send(());
                },
            )
            .ok_or("Nemo's voice is already downloading")?;
        self.adopt(job);
        Ok(())
    }

    /// Follows a download, which another window may have begun.
    fn adopt(&mut self, job: Arc<Fetching>) {
        self.fetched = job.about.clone();
        self.download = Some(job);
    }

    fn follow_download(&mut self) {
        let Some(job) = &self.download else { return };
        let result = job.done();
        self.fetched["bytes"] = json!(job.bytes());
        let Some(result) = result else { return };
        let cancelled = job.cancelled();
        self.download = None;
        self.fetched = match result {
            _ if cancelled => json!({ "phase": "cancelled" }),
            Ok(()) => json!({ "phase": "ready" }),
            Err(error) => json!({ "phase": "failed", "error": error }),
        };
    }

    /// Says what is new and whole in an answer, given as far as it is written.
    fn say(&mut self, args: &Json) -> Result<(), String> {
        let id = args["reply"].as_str().unwrap_or_default();
        if self.answer.as_ref().is_none_or(|answer| answer.id != id) {
            self.stop();
            // Until a sentence tells, the answer is taken to be in the language of the request.
            self.begin(id.into(), args);
        }
        let answer = self.answer.as_mut().ok_or("nothing to say")?;
        let sentences = answer.sentences.take(
            args["text"].as_str().unwrap_or_default(),
            args["done"] == true,
        );
        if sentences.is_empty() {
            return Ok(());
        }
        let mut spoken = Vec::new();
        for sentence in sentences {
            answer.language = speaking::language_of(&sentence, answer.language);
            spoken.push((sentence, answer.language));
        }
        let speaker = self.speaker()?;
        for (sentence, language) in spoken {
            speaker.say(sentence, language);
        }
        Ok(())
    }

    fn language(&self, args: &Json) -> Language {
        let before = self.answer.as_ref().map_or_else(speaking::system_language, |a| a.language);
        speaking::language_of(args["heard"].as_str().unwrap_or_default(), before)
    }

    fn begin(&mut self, id: String, args: &Json) -> Language {
        let language = self.language(args);
        self.answer = Some(Answer { id, sentences: Sentences::default(), language });
        language
    }

    /// The answer takes its time: a few words say that the person was heard. Nothing once the answer has begun.
    fn wait(&mut self, args: &Json) -> Result<(), String> {
        let id = args["reply"].as_str().unwrap_or_default();
        if self.answer.as_ref().is_some_and(|answer| answer.id == id) {
            return Ok(());
        }
        self.stop();
        let language = self.begin(id.into(), args);
        self.waits += 1;
        let words = WAITS[self.waits % WAITS.len()];
        let words = if language == Language::French { words.0 } else { words.1 };
        self.speaker()?.say(words.into(), language);
        Ok(())
    }

    /// Nemo's first words to someone who has just set Helm up, in the interface's language.
    fn greet(&mut self, args: &Json) -> Result<(), String> {
        self.stop();
        let (language, words) = if args["language"] == "fr" {
            (Language::French, GREETING.0)
        } else {
            (Language::English, GREETING.1)
        };
        self.answer = Some(Answer { id: "greeting".into(), sentences: Sentences::default(), language });
        self.speaker()?.say(words.into(), language);
        Ok(())
    }

    /// The person is speaking: the voice gets ready to answer.
    fn warm(&mut self) -> Result<(), String> {
        if speaking::installed(&self.dir()?) {
            let language = self.language(&Json::Null);
            self.speaker()?.warm(language);
        }
        Ok(())
    }

    /// Asks aloud for what Nemo waits for, in the language of what was last said.
    fn ask(&mut self, args: &Json) -> Result<(), String> {
        let language = self.language(args);
        let title = args["title"].as_str().unwrap_or_default();
        let question = question(args["what"].as_str().unwrap_or_default(), title, language)
            .ok_or("nothing to ask")?;
        self.stop();
        self.begin(format!("ask-{}", args["id"].as_str().unwrap_or_default()), args);
        self.speaker()?.say(question, language);
        Ok(())
    }

    /// What became of tasks, in the language of what was last said.
    fn tell(&mut self, args: &Json) -> Result<(), String> {
        let language = self.language(args);
        let words = news(args["tasks"].as_array().map_or(&[], Vec::as_slice), language);
        if words.is_empty() {
            return Err("nothing to tell".into());
        }
        self.begin("news".into(), args);
        let speaker = self.speaker()?;
        for sentence in words {
            speaker.say(sentence, language);
        }
        Ok(())
    }

    fn speaker(&mut self) -> Result<&Speaker, String> {
        if self.speaker.is_none() {
            self.speaker = Some((self.speak)(self.dir()?));
        }
        self.speaker.as_ref().ok_or_else(|| "nothing to say with".into())
    }

    fn stop(&mut self) {
        if let Some(speaker) = &self.speaker {
            speaker.stop();
        }
    }

    fn remove(&mut self) -> Result<PathBuf, String> {
        if DOWNLOAD.running().is_some() {
            return Err("Nemo's voice is still downloading".into());
        }
        self.stop();
        self.speaker = None;
        self.dir()
    }

    fn state(&self) -> Json {
        match self
            .speaker
            .as_ref()
            .map(Speaker::state)
            .unwrap_or_default()
        {
            State::Quiet => json!({ "phase": "quiet" }),
            State::Preparing => json!({ "phase": "preparing" }),
            State::Speaking => json!({ "phase": "speaking" }),
            State::Failed(error) => json!({ "phase": "failed", "error": error }),
        }
    }
}

/// `what`: zeron_proto::nemo::Asking. Always one thing, that a yes or a no answers.
fn question(what: &str, title: &str, language: Language) -> Option<String> {
    let french = match what {
        "keep" => format!("Je garde le travail de « {title} » ? Oui ou non ?"),
        "discard" => format!("Je jette pour de bon le travail de « {title} » ? Oui ou non ?"),
        "push" => format!("Je publie le projet {title} ? Oui ou non ?"),
        "start" => format!("Cinq agents travaillent déjà. J'en lance un autre pour « {title} » ? Oui ou non ?"),
        "message" => format!("J'écris à ta tâche « {title} » ? Oui ou non ?"),
        "answer" => format!("Je réponds à ta tâche « {title} » ? Oui ou non ?"),
        "stop" => format!("J'arrête ta tâche « {title} » ? Oui ou non ?"),
        "rename" => format!("Je renomme ta tâche « {title} » ? Oui ou non ?"),
        _ => return None,
    };
    let english = match what {
        "keep" => format!("Keep the work of {title}? Yes or no?"),
        "discard" => format!("Discard the work of {title} for good? Yes or no?"),
        "push" => format!("Push the project {title}? Yes or no?"),
        "start" => format!("Five agents are at work. Start another for {title}? Yes or no?"),
        "message" => format!("Write to your task {title}? Yes or no?"),
        "answer" => format!("Answer your task {title}? Yes or no?"),
        "stop" => format!("Stop your task {title}? Yes or no?"),
        "rename" => format!("Rename your task {title}? Yes or no?"),
        _ => return None,
    };
    Some(match language {
        Language::French => french,
        Language::English => english,
    })
}

/// More titles than this in a row say less than how many there are.
const NAMED: usize = 3;

/// One sentence for each thing that happened (ui/screens/settings/chimes.luau has the kinds), the good news last.
fn news(tasks: &[Json], language: Language) -> Vec<String> {
    let french = language == Language::French;
    let kinds = [
        ("failed", "s'est arrêtée sur une erreur", "se sont arrêtées sur une erreur", "stopped on an error", "stopped on an error"),
        ("limited", "est en pause, son abonnement est épuisé", "sont en pause, leur abonnement est épuisé", "is paused, its subscription ran out", "are paused, their subscription ran out"),
        ("input", "attend ta réponse", "attendent ta réponse", "is waiting for you", "are waiting for you"),
        ("done", "est finie", "sont finies", "is finished", "are finished"),
    ];
    let mut out = Vec::new();
    for (kind, fr_one, fr_more, en_one, en_more) in kinds {
        let titles: Vec<&str> = (tasks.iter())
            .filter(|t| t["kind"] == kind)
            .map(|t| t["title"].as_str().unwrap_or_default().trim())
            .collect();
        let (one, more, and) = if french { (fr_one, fr_more, "et") } else { (en_one, en_more, "and") };
        let quoted = |title: &str| if french { format!("« {title} »") } else { title.to_owned() };
        out.push(match titles.as_slice() {
            [] => continue,
            [""] if french => format!("Une tâche {one}."),
            [""] => format!("A task {one}."),
            [title] if french => format!("La tâche {} {one}.", quoted(title)),
            [title] => format!("The task {title} {one}."),
            [first @ .., last] if titles.len() <= NAMED && !titles.contains(&"") => {
                let first: Vec<String> = first.iter().map(|t| quoted(t)).collect();
                format!("{} {and} {} {more}.", first.join(", "), quoted(last))
            }
            _ if french => format!("{} tâches {more}.", titles.len()),
            _ => format!("{} tasks {more}.", titles.len()),
        });
    }
    out
}

pub(crate) struct Speech {
    service: RefCell<Service>,
    state: Shared,
    fetched: Shared,
}
impl Speech {
    /// The person has spoken over Nemo, or the call is over.
    pub(crate) fn hush(&self) {
        self.service.borrow_mut().stop();
        self.publish();
    }
    fn publish(&self) {
        let service = self.service.borrow();
        for (shared, now) in [
            (&self.state, service.state()),
            (&self.fetched, service.fetched.clone()),
        ] {
            let now = json_value(&now);
            if shared.signal().with_untracked(Value::clone) != now {
                shared.set(now);
            }
        }
    }
}

pub fn install(cx: &mut WindowContext, host: &ScriptHost) -> Rc<Speech> {
    let (wake, mut work) = zgx::task::latest::<()>();
    let dir = crate::engine::data_dir()
        .map(|data| data.join("models"))
        .zip(speaking::voice())
        .map(|(models, voice)| models.join(voice.id));
    let (changed, again) = (wake.clone(), wake.clone());
    let speak = move |dir| {
        let changed = changed.clone();
        Speaker::new(dir, move || {
            changed.send(());
        })
    };
    let me = Rc::new(Speech {
        service: RefCell::new(Service::new(dir, speak)),
        state: host.shared("speech", json_value(&json!({ "phase": "quiet" }))),
        fetched: host.shared("speech_download", json_value(&json!({ "phase": "idle" }))),
    });
    let weak = Rc::downgrade(&me);
    host.async_action("speech.call", move |asked: Value| {
        let (weak, wake) = (weak.clone(), wake.clone());
        async move {
            let me = weak.upgrade().ok_or("The window closed")?;
            let args = value_json(&asked);
            let mut answer = Json::Null;
            match args["op"].as_str() {
                Some("status") => answer = me.service.borrow().status()?,
                Some("download") => me.service.borrow_mut().start_download(wake.clone())?,
                Some("cancel_download") => {
                    if let Some(job) = &me.service.borrow().download {
                        job.cancel();
                    }
                }
                Some("remove") => {
                    let dir = me.service.borrow_mut().remove()?;
                    off_thread(move || {
                        if dir.exists() {
                            std::fs::remove_dir_all(dir)
                        } else {
                            Ok(())
                        }
                    })
                    .await
                    .ok_or("Nemo's voice couldn't be removed")?
                    .map_err(|error| error.to_string())?;
                }
                Some("ask") => me.service.borrow_mut().ask(&args)?,
                Some("greet") => me.service.borrow_mut().greet(&args)?,
                Some("tell") => me.service.borrow_mut().tell(&args)?,
                Some("wait") => me.service.borrow_mut().wait(&args)?,
                Some("warm") => me.service.borrow_mut().warm()?,
                Some("say") => me.service.borrow_mut().say(&args)?,
                Some("stop") => me.service.borrow_mut().stop(),
                _ => return Err("Unknown speech operation".to_string()),
            }
            wake.send(());
            me.publish();
            Ok(json_value(&answer))
        }
    });
    if let Some(job) = DOWNLOAD.running() {
        me.service.borrow_mut().adopt(job);
        again.send(());
    }
    let given = me.clone();
    cx.tasks.spawn(async move {
        while work.recv().await.is_some() {
            me.publish();
            while me.service.borrow().download.is_some() {
                me.service.borrow_mut().follow_download();
                me.publish();
                zgx::timer::sleep(Duration::from_millis(100)).await;
            }
        }
    });
    given
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;
    use zeron_voice::speaking::{Output, Sound, Synth};

    struct Words(Arc<Mutex<Vec<String>>>);
    impl Synth for Words {
        fn say(&mut self, sentence: &str, language: Language) -> speaking::Result<Sound> {
            self.0
                .lock()
                .unwrap()
                .push(format!("{language:?}: {sentence}"));
            Ok(Sound {
                samples: vec![0.],
                rate: 22_050,
            })
        }
    }
    struct Silence;
    impl Output for Silence {
        fn play(&mut self, _: &Sound, _: &dyn Fn() -> bool) -> speaking::Result<()> {
            Ok(())
        }
    }

    #[test]
    fn an_answer_is_said_once_as_it_is_written_and_a_new_one_from_its_start() {
        let words: Arc<Mutex<Vec<String>>> = Arc::default();
        let made = words.clone();
        let mut s = Service::new(Some("/nowhere".into()), move |_| {
            let made = made.clone();
            Speaker::with(move || Words(made.clone()), || Silence, || {})
        });
        let quiet = |s: &Service| {
            let end = std::time::Instant::now() + Duration::from_secs(20);
            while s.state()["phase"] != "quiet" {
                assert!(std::time::Instant::now() < end, "{}", s.state());
                std::thread::sleep(Duration::from_millis(2));
            }
        };
        let say = |s: &mut Service, reply: &str, text: &str, done: bool| {
            s.say(&json!({ "reply": reply, "heard": "Lance le menu, et vite", "text": text, "done": done })).unwrap();
            quiet(s);
        };
        say(&mut s, "m1", "Ok", false);
        assert!(words.lock().unwrap().is_empty());
        say(&mut s, "m1", "Ok. Claude a le", false);
        say(&mut s, "m1", "Ok. Claude a le menu", true);
        say(&mut s, "m1", "Ok. Claude a le menu", true);
        say(&mut s, "m2", "Fini. The build is ready.", true);
        assert_eq!(
            *words.lock().unwrap(),
            [
                "French: Ok.",
                "French: Claude a le menu",
                "French: Fini.",
                "English: The build is ready."
            ]
        );
    }

    #[test]
    fn tasks_that_end_together_are_told_together() {
        let tasks = |of: &[(&str, &str)]| -> Vec<Json> {
            of.iter().map(|(kind, title)| json!({ "kind": kind, "title": title })).collect()
        };
        let french = |of: &[(&str, &str)]| news(&tasks(of), Language::French);
        assert_eq!(french(&[("done", "Menu")]), ["La tâche « Menu » est finie."]);
        assert_eq!(
            french(&[("done", "Menu"), ("input", "Carte"), ("done", "Jeu"), ("done", "Site")]),
            ["La tâche « Carte » attend ta réponse.", "« Menu », « Jeu » et « Site » sont finies."]
        );
        assert_eq!(french(&[("limited", "A"), ("limited", "B"), ("limited", "C"), ("limited", "D")]), ["4 tâches sont en pause, leur abonnement est épuisé."]);
        assert_eq!(news(&tasks(&[("failed", "Menu"), ("failed", "")]), Language::English), ["2 tasks stopped on an error."]);
        assert_eq!(news(&tasks(&[("done", "Menu")]), Language::English), ["The task Menu is finished."]);
        assert!(news(&[], Language::French).is_empty());
    }

    #[test]
    fn a_wait_is_covered_once_and_the_answer_follows_it() {
        let words: Arc<Mutex<Vec<String>>> = Arc::default();
        let made = words.clone();
        let mut s = Service::new(Some("/nowhere".into()), move |_| {
            let made = made.clone();
            Speaker::with(move || Words(made.clone()), || Silence, || {})
        });
        let heard = "Où en est le menu ?";
        for _ in 0..2 {
            s.wait(&json!({ "reply": "m1", "heard": heard })).unwrap();
        }
        s.say(&json!({ "reply": "m1", "heard": heard, "text": "Le menu est prêt.", "done": true })).unwrap();
        s.wait(&json!({ "reply": "m1", "heard": heard })).unwrap();
        let end = std::time::Instant::now() + Duration::from_secs(20);
        while s.state()["phase"] != "quiet" {
            assert!(std::time::Instant::now() < end);
            std::thread::sleep(Duration::from_millis(2));
        }
        assert_eq!(*words.lock().unwrap(), ["French: Je regarde.", "French: Le menu est prêt."]);
    }

    #[test]
    fn what_nemo_waits_for_is_asked_in_the_language_of_the_talk() {
        let words: Arc<Mutex<Vec<String>>> = Arc::default();
        let made = words.clone();
        let mut s = Service::new(Some("/nowhere".into()), move |_| {
            let made = made.clone();
            Speaker::with(move || Words(made.clone()), || Silence, || {})
        });
        let mut ask = |what: &str, heard: &str| {
            s.ask(&json!({ "id": "a1", "what": what, "title": "Menu", "heard": heard }))
        };
        ask("keep", "Garde le menu, c'est très bien").unwrap();
        let end = std::time::Instant::now() + Duration::from_secs(20);
        while words.lock().unwrap().is_empty() {
            assert!(std::time::Instant::now() < end);
            std::thread::sleep(Duration::from_millis(2));
        }
        assert_eq!(words.lock().unwrap()[0], "French: Je garde le travail de « Menu » ? Oui ou non ?");
        assert!(ask("dance", "").is_err());
        for what in ["keep", "discard", "push", "start", "message", "answer", "stop", "rename"] {
            assert!(question(what, "Menu", Language::English).unwrap().ends_with("Yes or no?"));
        }
    }

    #[test]
    fn nemo_greets_in_the_interface_s_language() {
        let words: Arc<Mutex<Vec<String>>> = Arc::default();
        let made = words.clone();
        let mut s = Service::new(Some("/nowhere".into()), move |_| {
            let made = made.clone();
            Speaker::with(move || Words(made.clone()), || Silence, || {})
        });
        for (language, said) in [("fr", "French: Salut"), ("zh-Hans", "English: Hi")] {
            words.lock().unwrap().clear();
            s.greet(&json!({ "language": language })).unwrap();
            let end = std::time::Instant::now() + Duration::from_secs(20);
            while words.lock().unwrap().is_empty() {
                assert!(std::time::Instant::now() < end);
                std::thread::sleep(Duration::from_millis(2));
            }
            assert!(words.lock().unwrap()[0].starts_with(said));
        }
    }

    #[test]
    fn a_download_says_how_far_it_is_and_how_it_ended() {
        let mut s = Service::new(None, |_| unreachable!());
        assert!(s.status().is_err());
        for (cancelled, result, ends) in [
            (false, Ok(()), "ready"),
            (true, Err("stopped".into()), "cancelled"),
            (false, Err("offline".to_string()), "failed"),
        ] {
            let job = Arc::new(Fetching::new(Json::Null));
            job.progress(7);
            if cancelled {
                job.cancel();
            }
            s.download = Some(job.clone());
            s.fetched = json!({ "phase": "downloading", "bytes": 0, "total": 9 });
            s.follow_download();
            assert_eq!(
                (&s.fetched["phase"], &s.fetched["bytes"]),
                (&json!("downloading"), &json!(7))
            );
            job.finish(result);
            s.follow_download();
            assert_eq!(s.fetched["phase"], ends);
            assert!(s.download.is_none());
        }
        assert_eq!(s.fetched["error"], "offline");
    }
}
