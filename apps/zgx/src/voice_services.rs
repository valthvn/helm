//! The voice services the person has a key for (zeron_voice::cloud), for the interface: `voice_services.*` keep the
//! keys, list the voices, and choose who listens and who speaks. The keys stay in a file only this person can read,
//! and never go back to the interface.

use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
    rc::Rc,
    sync::{Mutex, PoisonError},
};

use serde_json::{Value as Json, json};
use zeron_voice::{
    cloud::{self, Account, Guest, Key, Service, Trouble},
    speaking,
};
use zgx_script::{ScriptHost, Value};

use crate::{
    plugins::{json_value, off_thread, value_json},
    speech::{GREETING, Speech},
};

type Keys = BTreeMap<String, String>;

/// Two windows never write at once.
static WRITING: Mutex<()> = Mutex::new(());

fn file() -> Result<PathBuf, String> {
    let data = crate::engine::data_dir().ok_or("Helm's data folder isn't known")?;
    Ok(data.join("voice-keys.json"))
}

fn read(file: &Path) -> Keys {
    (std::fs::read(file).ok())
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default()
}

/// Never seen by others, even while it is being written.
fn write(file: &Path, keys: &Keys) -> std::io::Result<()> {
    use std::io::Write as _;
    let new = file.with_extension("new");
    let _ = std::fs::remove_file(&new);
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    let mut to = options.open(&new)?;
    to.write_all(&serde_json::to_vec_pretty(keys)?)?;
    to.sync_all()?;
    drop(to);
    std::fs::rename(&new, file)
}

fn change(file: &Path, change: impl FnOnce(&mut Keys)) -> Result<(), String> {
    let _alone = WRITING.lock().unwrap_or_else(PoisonError::into_inner);
    let mut keys = read(file);
    change(&mut keys);
    write(file, &keys).map_err(|error| format!("The key couldn't be saved: {error}"))
}

fn account(file: &Path, service: Service) -> Option<Account> {
    let key = Key::new(read(file).get(service.id())?)?;
    Some(Account::new(service, key))
}

fn service(args: &Json) -> Result<Service, String> {
    Service::of_id(args["service"].as_str().unwrap_or_default()).ok_or_else(|| "No such voice service".into())
}

fn known(file: &Path, args: &Json) -> Result<Account, String> {
    account(file, service(args)?).ok_or_else(|| "This service has no key yet".into())
}

fn status(file: &Path) -> Json {
    let keys = read(file);
    let all = Service::ALL.map(|s| {
        json!({
            "id": s.id(), "name": s.name(), "speaks": s.speaks(), "page": s.keys_page(),
            "key": keys.contains_key(s.id()),
        })
    });
    json!(all)
}

/// What went wrong, for the interface to say in the person's language.
fn trouble(account: &Account, trouble: &Trouble) -> Json {
    json!({ "why": trouble.code(), "detail": account.explain(trouble) })
}

/// The service that listens and the one that speaks, as chosen, each only while it has a key.
fn chosen(file: &Path, args: &Json) -> (Option<Account>, Option<Guest>) {
    let of = |key: &str| {
        Service::of_id(args[key].as_str().unwrap_or_default()).and_then(|s| account(file, s))
    };
    let guest = of("speak").filter(|a| a.service.speaks()).map(|account| {
        let voice = args["voice"].as_str().filter(|v| !v.is_empty()).unwrap_or(account.service.voice());
        Guest { voice: voice.to_owned(), account }
    });
    (of("listen"), guest)
}

pub fn install(host: &ScriptHost, speech: Rc<Speech>) {
    host.async_action("voice_services.status", move |_: Value| async move { Ok(json_value(&status(&file()?))) });
    // The key is tried before it is kept.
    host.async_action("voice_services.set_key", move |asked: Value| {
        let allowed = crate::plugins::preview::refuse("voice_services.set_key");
        async move {
            allowed?;
            let args = value_json(&asked);
            let (file, service) = (file()?, service(&args)?);
            let Some(key) = Key::new(args["key"].as_str().unwrap_or_default()) else {
                return Ok(json_value(&json!({ "why": "key" })));
            };
            let answer = off_thread(move || {
                let account = Account::new(service, key);
                if let Err(why) = account.check() {
                    return Ok(trouble(&account, &why));
                }
                change(&file, |keys| {
                    keys.insert(service.id().into(), account.key().reveal().into());
                })?;
                Ok::<_, String>(json!({ "ok": true }))
            });
            Ok(json_value(&answer.await.ok_or("The key couldn't be tried")??))
        }
    });
    host.async_action("voice_services.forget", move |asked: Value| {
        let allowed = crate::plugins::preview::refuse("voice_services.forget");
        async move {
            allowed?;
            let service = service(&value_json(&asked))?;
            change(&file()?, |keys| {
                keys.remove(service.id());
            })?;
            Ok(Value::Nil)
        }
    });
    host.async_action("voice_services.voices", move |asked: Value| async move {
        let account = known(&file()?, &value_json(&asked))?;
        let answer = off_thread(move || match account.voices() {
            Ok(all) => {
                json!({ "voices": all.iter().map(|v| json!({ "id": v.id, "name": v.name })).collect::<Vec<_>>() })
            }
            Err(why) => trouble(&account, &why),
        });
        Ok::<_, String>(json_value(&answer.await.ok_or("The voices couldn't be listed")?))
    });
    let voice = speech.clone();
    // Their greeting is made for the occasion, and paid for like any other sentence.
    host.async_action("voice_services.hear", move |asked: Value| {
        let voice = voice.clone();
        async move {
            let args = value_json(&asked);
            let account = known(&file()?, &args)?;
            let who = args["voice"].as_str().filter(|v| !v.is_empty()).unwrap_or(account.service.voice()).to_owned();
            let french = args["language"] == "fr";
            let (words, language) = if french {
                (GREETING.0, speaking::Language::French)
            } else {
                (GREETING.1, speaking::Language::English)
            };
            let made = off_thread(move || account.say(words, language, &who).map_err(|why| trouble(&account, &why)));
            Ok::<_, String>(json_value(&match made.await.ok_or("This voice couldn't be heard")? {
                Ok(sound) => {
                    voice.play(sound)?;
                    json!({ "ok": true })
                }
                Err(why) => why,
            }))
        }
    });
    host.async_action("voice_services.use", move |asked: Value| {
        // A look that isn't trusted doesn't send the person's voice anywhere new.
        let allowed = crate::plugins::preview::refuse("voice_services.use");
        let speech = speech.clone();
        async move {
            allowed?;
            let (listens, speaks) = chosen(&file()?, &value_json(&asked));
            cloud::listen_with(listens);
            speech.invite(speaks);
            Ok::<_, String>(Value::Nil)
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_are_kept_for_this_person_alone_and_never_told() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("voice-keys.json");
        for (service, key) in [("xai", "secret-key-1"), ("openai", "secret-key-2")] {
            change(&file, |keys| {
                keys.insert(service.into(), key.into());
            })
            .unwrap();
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(std::fs::metadata(&file).unwrap().permissions().mode() & 0o777, 0o600);
        }
        let told = status(&file);
        assert!(!told.to_string().contains("secret"));
        let with: Vec<_> = (told.as_array().unwrap().iter()).filter(|s| s["key"] == true).map(|s| &s["id"]).collect();
        assert_eq!(with, ["xai", "openai"]);
        change(&file, |keys| {
            keys.remove("xai");
        })
        .unwrap();
        assert!(account(&file, Service::Xai).is_none() && account(&file, Service::OpenAi).is_some());
    }

    #[test]
    fn a_service_is_only_used_for_what_it_does_and_with_a_key() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("voice-keys.json");
        change(&file, |keys| {
            keys.insert("openai".into(), "secret-key-2".into());
            keys.insert("gemini".into(), "secret-key-3".into());
        })
        .unwrap();
        let (listens, speaks) = chosen(&file, &json!({ "listen": "openai", "speak": "gemini" }));
        assert_eq!(listens.unwrap().service, Service::OpenAi);
        assert_eq!(speaks.unwrap().voice, "Charon");
        assert_eq!(chosen(&file, &json!({ "listen": "xai", "speak": "openai" })), (None, None));
        assert_eq!(chosen(&file, &json!({ "listen": "", "speak": "" })), (None, None));
    }
}
