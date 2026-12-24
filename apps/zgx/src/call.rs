//! The call with Nemo (zeron_voice::call) for the interface: `call.call` starts it, mutes it and hangs up, `nemo.call`
//! says where it is and what was heard.

use std::{cell::RefCell, path::PathBuf, rc::Rc};

use serde_json::{Value as Json, json};
use zeron_voice::call::{Call, Event};
use zgx_desktop::WindowContext;
use zgx_script::{ScriptHost, Shared, Value};

use crate::{
    dictation::{Access, REFUSED, access, model_dir},
    plugins::{json_value, value_json},
    speech::Speech,
};

trait Line {
    fn mute(&self, muted: bool);
    fn poll(&mut self) -> Option<Event>;
}
impl Line for Call {
    fn mute(&self, muted: bool) {
        Call::mute(self, muted);
    }
    fn poll(&mut self) -> Option<Event> {
        Call::poll(self)
    }
}

type Open = Box<dyn Fn(PathBuf, Option<String>) -> Result<Box<dyn Line>, String>>;

struct Service {
    models: Option<PathBuf>,
    open: Open,
    line: Option<Box<dyn Line>>,
    /// Someone is speaking.
    voice: bool,
    /// Things said whose words aren't known yet.
    waiting: usize,
    opened: bool,
    muted: bool,
    /// Grows with each thing heard.
    n: u64,
    heard: Json,
    error: Option<String>,
}

impl Service {
    fn new(models: Option<PathBuf>, open: Open) -> Self {
        Self {
            models,
            open,
            line: None,
            voice: false,
            waiting: 0,
            opened: false,
            muted: false,
            n: 0,
            heard: Json::Null,
            error: None,
        }
    }

    fn start(&mut self, args: &Json) -> Result<(), String> {
        if self.line.is_some() {
            return Ok(());
        }
        let models = (self.models.as_ref()).ok_or("Helm's data folder isn't known")?;
        let dir = model_dir(models, args)?;
        let away = zeron_voice::cloud::listens();
        if !away && !zeron_voice::cpu_supported() {
            return Err(zeron_voice::CPU_UNSUPPORTED.into());
        }
        if !away && !zeron_voice::installed(&dir) {
            return Err("no_model".into());
        }
        let device = args["device"].as_str().filter(|s| !s.is_empty());
        self.line = Some((self.open)(dir, device.map(str::to_owned))?);
        (self.voice, self.waiting, self.opened, self.muted) = (false, 0, false, false);
        self.heard = Json::Null;
        self.error = None;
        Ok(())
    }

    fn mute(&mut self, muted: bool) {
        if let Some(line) = &self.line {
            line.mute(muted);
            self.muted = muted;
            // What was being said goes with the microphone.
            self.voice = false;
        }
    }

    fn hang_up(&mut self) {
        self.line = None;
    }

    /// Whether something was said, for Nemo to be quiet.
    fn follow(&mut self) -> bool {
        let mut said = false;
        while let Some(event) = self.line.as_mut().and_then(|line| line.poll()) {
            match event {
                Event::Listening => self.opened = true,
                Event::Voice => self.voice = !self.muted,
                Event::Finished => {
                    self.voice = false;
                    self.waiting += 1;
                }
                Event::Words(words) => {
                    self.waiting = self.waiting.saturating_sub(1);
                    let words = zeron_voice::words::put_right(&words);
                    if !words.is_empty() {
                        said = true;
                        self.n += 1;
                        self.heard = json!({ "n": self.n, "text": words, "answer": consent(&words) });
                    }
                }
                Event::Failed(error) => {
                    self.error = Some(error);
                    self.line = None;
                    said = true;
                }
            }
        }
        said
    }

    fn state(&self) -> Json {
        let phase = if self.line.is_none() {
            "off"
        } else if self.voice {
            "hearing"
        } else if self.waiting > 0 {
            "finishing"
        } else if !self.opened {
            "starting"
        } else {
            "listening"
        };
        let on = self.line.is_some();
        json!({ "phase": phase, "muted": on && self.muted, "heard": self.heard, "error": self.error })
    }
}

/// A yes (true) or a no (false) and nothing else: "yes, but later" is neither.
fn consent(words: &str) -> Option<bool> {
    const YES: &[&str] = &[
        "oui", "ouais", "ouaip", "ok", "okay", "d'accord", "vas-y", "vas y", "allez-y", "fais-le", "fais le",
        "je confirme", "c'est bon", "bien sûr", "yes", "yeah", "yep", "sure", "go ahead", "do it", "i confirm",
    ];
    const NO: &[&str] = &[
        "non", "nan", "surtout pas", "ne le fais pas", "pas du tout", "laisse tomber", "annule", "no", "nope",
        "don't", "do not", "don't do it", "never mind", "cancel",
    ];
    const NOTHING: &[&str] = &[
        "nemo", "némo", "capitaine", "captain", "s'il te plaît", "s'il te plait", "please", "merci", "thanks",
        "thank you", "euh", "ben", "bah", "alors", "well", "uh", "um",
    ];
    let plain: String = (words.to_lowercase().replace('’', "'").chars())
        .map(|c| if c.is_alphanumeric() || "'-".contains(c) { c } else { ' ' })
        .collect();
    let words: Vec<&str> = plain.split_whitespace().collect();
    let mut rest = &words[..];
    let mut answer = None;
    while !rest.is_empty() {
        // The longest that fits, so that "do it" isn't seen in "don't do it".
        let longest = |list: &[&str]| {
            (list.iter())
                .map(|phrase| phrase.split(' ').collect::<Vec<_>>())
                .filter(|phrase| rest.starts_with(phrase))
                .map(|phrase| phrase.len())
                .max()
                .unwrap_or(0)
        };
        let (yes, no, nothing) = (longest(YES), longest(NO), longest(NOTHING));
        let taken = yes.max(no).max(nothing);
        if taken == 0 {
            return None;
        }
        if nothing < taken {
            let this = yes > no;
            if answer.is_some_and(|before| before != this) {
                return None;
            }
            answer = Some(this);
        }
        rest = &rest[taken..];
    }
    answer
}

struct OnCall {
    service: RefCell<Service>,
    state: Shared,
}
impl OnCall {
    fn publish(&self) {
        let now = json_value(&self.service.borrow().state());
        if self.state.signal().with_untracked(Value::clone) != now {
            self.state.set(now);
        }
    }
}

pub fn install(cx: &mut WindowContext, host: &ScriptHost, speech: Rc<Speech>) {
    let (wake, mut work) = zgx::task::latest::<()>();
    let changed = wake.clone();
    let open = move |dir, device| {
        match access() {
            Access::Granted => {}
            // The system asks the person; they call again once they have answered.
            Access::Asked(_) => return Err(REFUSED.into()),
            Access::Refused(why) => return Err(why),
        }
        let changed = changed.clone();
        match Call::start(dir, device, move || {
            changed.send(());
        }) {
            Ok(call) => Ok(Box::new(call) as Box<dyn Line>),
            Err(_) if zeron_voice::busy() => Err("busy".into()),
            Err(error) => Err(error.to_string()),
        }
    };
    let models = crate::engine::data_dir().map(|data| data.join("models"));
    let me = Rc::new(OnCall {
        service: RefCell::new(Service::new(models, Box::new(open))),
        state: host.shared("nemo.call", json_value(&json!({ "phase": "off", "muted": false }))),
    });
    let weak = Rc::downgrade(&me);
    let quiet = speech.clone();
    host.async_action("call.call", move |asked: Value| {
        let (weak, quiet) = (weak.clone(), quiet.clone());
        async move {
            let me = weak.upgrade().ok_or("The window closed")?;
            let args = value_json(&asked);
            match args["op"].as_str() {
                Some("start") => {
                    // What a service did while dictating isn't news in this call.
                    let _ = zeron_voice::cloud::stopped_listening();
                    me.service.borrow_mut().start(&args)?;
                }
                Some("mute") => me.service.borrow_mut().mute(args["on"] == true),
                Some("hang_up") => {
                    me.service.borrow_mut().hang_up();
                    // Nemo never speaks outside a call.
                    quiet.hush();
                }
                _ => return Err("Unknown call operation".to_string()),
            }
            me.publish();
            Ok(Value::Nil)
        }
    });
    cx.tasks.spawn(async move {
        while work.recv().await.is_some() {
            if me.service.borrow_mut().follow() {
                speech.hush();
            }
            if let Some(service) = zeron_voice::cloud::stopped_listening() {
                speech.owe(service);
            }
            me.publish();
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{cell::Cell, collections::VecDeque};

    #[derive(Default)]
    struct Script {
        events: RefCell<VecDeque<Event>>,
        muted: Cell<bool>,
    }
    struct Fake(Rc<Script>);
    impl Line for Fake {
        fn mute(&self, muted: bool) {
            self.0.muted.set(muted);
        }
        fn poll(&mut self) -> Option<Event> {
            self.0.events.borrow_mut().pop_front()
        }
    }

    fn on_call() -> (Service, Rc<Script>) {
        let script = Rc::<Script>::default();
        let mut s = Service::new(None, Box::new(|_, _| unreachable!()));
        s.line = Some(Box::new(Fake(script.clone())));
        (s, script)
    }
    fn after(s: &mut Service, script: &Script, event: Event) -> (String, bool) {
        script.events.borrow_mut().push_back(event);
        let said = s.follow();
        (s.state()["phase"].as_str().unwrap().into(), said)
    }

    #[test]
    fn a_call_says_where_it_is_and_what_it_heard() {
        let (mut s, script) = on_call();
        assert_eq!(s.state()["phase"], "starting");
        let mut then = |event| after(&mut s, &script, event);
        assert_eq!(then(Event::Listening), ("listening".into(), false));
        assert_eq!(then(Event::Voice), ("hearing".into(), false));
        assert_eq!(then(Event::Finished), ("finishing".into(), false));
        // They go on before the first words are known.
        assert_eq!(then(Event::Voice), ("hearing".into(), false));
        assert_eq!(then(Event::Words("Range le port.".into())), ("hearing".into(), true));
        assert_eq!(then(Event::Finished), ("finishing".into(), false));
        assert_eq!(then(Event::Words(String::new())), ("listening".into(), false));
        assert_eq!(s.state()["heard"], json!({ "n": 1, "text": "Range le port.", "answer": null }));
        s.hang_up();
        assert_eq!(s.state()["phase"], "off");
    }

    #[test]
    fn muted_the_call_goes_on_and_a_failure_ends_it() {
        let (mut s, script) = on_call();
        after(&mut s, &script, Event::Listening);
        after(&mut s, &script, Event::Voice);
        s.mute(true);
        assert!(script.muted.get());
        assert_eq!((&s.state()["phase"], &s.state()["muted"]), (&json!("listening"), &json!(true)));
        let (phase, said) = after(&mut s, &script, Event::Failed("No microphone available".into()));
        assert_eq!((phase.as_str(), said), ("off", true));
        assert_eq!(s.state()["error"], "No microphone available");
        assert_eq!(s.state()["muted"], false);
    }

    #[test]
    fn only_a_plain_yes_or_no_is_an_answer() {
        for yes in ["Oui.", "Ouais, vas-y !", "Oui, c'est bon, merci Nemo.", "Yes, please.", "D’accord", "Go ahead."] {
            assert_eq!(consent(yes), Some(true), "{yes}");
        }
        for no in ["Non.", "Non, surtout pas !", "No, don't do it.", "Euh… nan."] {
            assert_eq!(consent(no), Some(false), "{no}");
        }
        for neither in [
            "",
            "Merci Nemo.",
            "Oui, mais plus tard.",
            "Oui et lance les tests.",
            "Oui, non.",
            "Range le port.",
            "Yes or no?",
            "Not yet",
        ] {
            assert_eq!(consent(neither), None, "{neither}");
        }
    }
}
