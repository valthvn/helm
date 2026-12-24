//! What Nemo remembers between conversations: a text file for the person's preferences and one for each project. The
//! person reads, edits and deletes them as they like. Nemo adds or removes one line at a time and never writes a file
//! over, so what the person changed stays changed.

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use serde::Serialize;

use crate::EngineError;

const PREFERENCES: &str = "preferences";
const PREFERENCES_TITLE: &str = "Preferences";
const ABOUT_FILE: &str = "What Nemo remembers. Edit or delete anything here: Nemo respects it.";
const LONGEST_LINE: usize = 300;
/// Past this a file is full: Nemo reads all of it at the start of every conversation.
const LARGEST_FILE: usize = 8 * 1024;
const MOST_TOLD: usize = 24 * 1024;

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Remembered {
    /// The project's id; none for the preferences.
    pub project: Option<String>,
    pub name: String,
    pub folder: String,
    pub file: String,
    pub lines: usize,
    pub text: String,
}

/// What a memory is about: the person's preferences, or a project by id and name.
#[derive(Debug, Clone, Copy)]
pub struct About<'a> {
    pub project: Option<(&'a str, &'a str)>,
}

#[derive(Clone)]
pub struct Memory {
    inner: Arc<Inner>,
}

struct Inner {
    folder: PathBuf,
    /// Held over each change. By file key, the lines Nemo wrote: one that is gone was taken away by the person.
    written: Mutex<BTreeMap<String, Vec<String>>>,
    /// What each conversation was told at its start.
    told: Mutex<HashMap<String, String>>,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

fn refuse(why: &str) -> EngineError {
    EngineError::Other(why.into())
}

fn one_line(text: &str) -> String {
    let line = text.split_whitespace().collect::<Vec<_>>().join(" ");
    line.trim_start_matches(['-', '*', '#', ' ']).trim().to_owned()
}

/// The words of a line as Nemo wrote or was shown it, without its bullet.
fn words(line: &str) -> &str {
    let line = line.trim();
    line.strip_prefix("- ").or_else(|| line.strip_prefix("* ")).unwrap_or(line).trim()
}

/// Whether a line may hold a password, a key or the like. Says yes when in doubt.
fn may_hold_a_secret(line: &str) -> bool {
    if zeron_proto::redact::redact_output(line) != line || line.contains("PRIVATE KEY") {
        return true;
    }
    let lower = line.to_lowercase();
    let named = [
        "password", "passwd", "passphrase", "passcode", "mot de passe", "api key", "api-key", "apikey", "clé api",
        "clé d'api", "clé secrète", "secret key", "access token", "jeton", "credential", "code pin", "pin code",
    ]
    .iter()
    .filter_map(|name| lower.find(name).map(|at| &lower[at + name.len()..]))
    .any(|rest| {
        rest.contains([':', '='])
            || rest.split(|c: char| !c.is_alphanumeric()).any(|w| matches!(w, "is" | "est" | "was" | "are" | "sont"))
    });
    named || line.split(|c: char| c.is_whitespace() || matches!(c, '"' | '\'' | '`' | ',' | '(' | ')')).any(looks_random)
}

/// A long run of letters and digits that is no word, path or address.
fn looks_random(word: &str) -> bool {
    word.len() >= 20
        && !word.contains(['/', '\\', '.', '@'])
        && word.chars().any(|c| c.is_ascii_digit())
        && word.chars().any(|c| c.is_ascii_alphabetic())
        && word.chars().all(|c| c.is_ascii_alphanumeric() || "_-+=:".contains(c))
        && word.split(['-', '_']).any(|part| part.len() >= 12)
}

/// A project's id as the end of a file name: itself when that is safe, so that the file can be told by eye.
fn file_key(project: &str) -> String {
    project
        .bytes()
        .map(|b| match b {
            b'a'..=b'z' | b'0'..=b'9' | b'-' => char::from(b).to_string(),
            other => format!("_{other:02x}"),
        })
        .collect()
}

fn slug(name: &str) -> String {
    let slug: String = name.to_lowercase().chars().map(|c| if c.is_alphanumeric() { c } else { '-' }).take(40).collect();
    let slug = slug.trim_matches('-').to_owned();
    if slug.is_empty() { "project".into() } else { slug }
}

fn project_of(file: &str) -> Option<String> {
    let key = file.strip_suffix(".md")?.rsplit_once('.')?.1;
    let mut bytes = Vec::new();
    let mut rest = key.bytes();
    while let Some(b) = rest.next() {
        if b == b'_' {
            let hex = [rest.next()?, rest.next()?];
            bytes.push(u8::from_str_radix(std::str::from_utf8(&hex).ok()?, 16).ok()?);
        } else {
            bytes.push(b);
        }
    }
    String::from_utf8(bytes).ok()
}

impl Memory {
    pub fn open(store_root: &Path) -> Self {
        let folder = store_root.join("nemo-memory");
        let written = std::fs::read(folder.join(".written.json"))
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default();
        Self {
            inner: Arc::new(Inner { folder, written: Mutex::new(written), told: Mutex::default() }),
        }
    }

    /// The memory files there are, the preferences first.
    pub fn list(&self) -> Result<Vec<Remembered>, EngineError> {
        let entries = match std::fs::read_dir(&self.inner.folder) {
            Ok(entries) => entries,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(error) => return Err(error.into()),
        };
        let mut out = Vec::new();
        for entry in entries {
            let entry = entry?;
            let file = entry.file_name().to_string_lossy().into_owned();
            let project = project_of(&file);
            if file != format!("{PREFERENCES}.md") && project.is_none() {
                continue;
            }
            let Ok(text) = std::fs::read_to_string(entry.path()) else {
                tracing::warn!(%file, "a memory file isn't text; left alone");
                continue;
            };
            let title = text.lines().find_map(|l| l.strip_prefix("# ")).map(str::trim).filter(|t| !t.is_empty());
            out.push(Remembered {
                name: title.map_or_else(|| file.trim_end_matches(".md").to_owned(), str::to_owned),
                project,
                folder: self.inner.folder.to_string_lossy().into_owned(),
                file,
                lines: text
                    .lines()
                    .filter(|l| !l.trim().is_empty() && !l.starts_with('#') && l.trim() != ABOUT_FILE)
                    .count(),
                text,
            });
        }
        out.sort_by(|a, b| (a.project.is_some(), a.name.to_lowercase()).cmp(&(b.project.is_some(), b.name.to_lowercase())));
        Ok(out)
    }

    fn key(about: &About<'_>) -> String {
        about.project.map_or_else(|| PREFERENCES.to_owned(), |(id, _)| id.to_owned())
    }

    /// The file about it as it is now, or as it would be named.
    fn place(&self, about: &About<'_>) -> Result<(PathBuf, Option<String>), EngineError> {
        let folder = &self.inner.folder;
        let path = match about.project {
            None => folder.join(format!("{PREFERENCES}.md")),
            Some((id, name)) => {
                let found = self.list()?.into_iter().find(|r| r.project.as_deref() == Some(id));
                folder.join(found.map_or_else(|| format!("{}.{}.md", slug(name), file_key(id)), |r| r.file))
            }
        };
        match std::fs::read_to_string(&path) {
            Ok(text) => Ok((path, Some(text))),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok((path, None)),
            // Not text any more, or out of reach: nothing is written over it.
            Err(error) => Err(error.into()),
        }
    }

    fn keep_written(&self, written: &mut BTreeMap<String, Vec<String>>, next: BTreeMap<String, Vec<String>>) -> Result<(), EngineError> {
        let bytes = serde_json::to_vec_pretty(&next).map_err(|e| EngineError::Other(e.to_string()))?;
        crate::private_file::write_private_atomic(&self.inner.folder.join(".written.json"), &bytes)?;
        *written = next;
        Ok(())
    }

    /// Adds one line. False when it is there already.
    pub fn remember(&self, about: &About<'_>, text: &str, person_asked: bool) -> Result<bool, EngineError> {
        let line = one_line(text);
        if line.is_empty() {
            return Err(refuse("there is nothing to remember"));
        }
        if line.chars().count() > LONGEST_LINE {
            return Err(refuse("a memory is one short sentence, 300 characters at most"));
        }
        if may_hold_a_secret(&line) {
            return Err(refuse("this may hold a password or a key, which is never written to memory"));
        }
        let mut written = lock(&self.inner.written);
        let (path, now) = self.place(about)?;
        let current = now.unwrap_or_default();
        if current.lines().any(|l| words(l).eq_ignore_ascii_case(&line)) {
            return Ok(false);
        }
        let key = Self::key(about);
        let taken_away = written.get(&key).is_some_and(|lines| lines.iter().any(|l| l.eq_ignore_ascii_case(&line)));
        if taken_away && !person_asked {
            return Err(refuse("the person took this out of your memory: leave it out unless they ask for it again"));
        }
        if current.len() + line.len() > LARGEST_FILE {
            return Err(refuse("this memory is full: forget what no longer matters first"));
        }
        let end = if current.contains("\r\n") { "\r\n" } else { "\n" };
        let mut next = current;
        if next.trim().is_empty() {
            let title = about.project.map_or(PREFERENCES_TITLE, |(_, name)| name);
            next = format!("# {}{end}{end}{ABOUT_FILE}{end}{end}", one_line(title));
        } else if !next.ends_with('\n') {
            next.push_str(end);
        }
        next.push_str(&format!("- {line}{end}"));
        // Known as Nemo's first: a line that couldn't be written is then only refused a second time.
        if !taken_away {
            let mut known = written.clone();
            known.entry(key).or_default().push(line);
            self.keep_written(&mut written, known)?;
        }
        crate::private_file::write_private_atomic(&path, next.as_bytes())?;
        Ok(true)
    }

    /// Takes out one line, as it reads in the file. One the person wrote or changed is theirs, unless they ask.
    pub fn forget(&self, about: &About<'_>, text: &str, person_asked: bool) -> Result<(), EngineError> {
        let line = words(text);
        let mut written = lock(&self.inner.written);
        let (path, now) = self.place(about)?;
        let current = now.unwrap_or_default();
        let Some(at) = current.lines().position(|l| !line.is_empty() && words(l) == line) else {
            return Err(refuse("no line of this memory reads like that: see read_memory"));
        };
        let key = Self::key(about);
        let own = written.get(&key).is_some_and(|lines| lines.iter().any(|l| l == line));
        if !own && !person_asked {
            return Err(refuse("the person wrote this line themselves: leave it unless they ask"));
        }
        let next: String = current.split_inclusive('\n').enumerate().filter(|(i, _)| *i != at).map(|(_, l)| l).collect();
        crate::private_file::write_private_atomic(&path, next.as_bytes())?;
        let mut known = written.clone();
        if let Some(lines) = known.get_mut(&key) {
            lines.retain(|l| l != line);
        }
        self.keep_written(&mut written, known)
    }

    /// Deletes a whole file, for the person. What Nemo had written there is remembered as taken away.
    pub fn delete(&self, project: Option<&str>) -> Result<(), EngineError> {
        let _written = lock(&self.inner.written);
        if let Some(found) = self.list()?.into_iter().find(|r| r.project.as_deref() == project) {
            std::fs::remove_file(self.inner.folder.join(found.file))?;
        }
        Ok(())
    }

    /// What a conversation is told at its start, and again until it has `begun`: the same from then on, for a change of
    /// instructions restarts its agent.
    pub(crate) fn told(&self, chat: &str, begun: bool) -> String {
        let mut told = lock(&self.inner.told);
        if begun && let Some(known) = told.get(chat) {
            return known.clone();
        }
        let now = self.as_told();
        told.insert(chat.to_owned(), now.clone());
        now
    }

    fn as_told(&self) -> String {
        let files = self.list().unwrap_or_else(|error| {
            tracing::warn!(%error, "Nemo's memory couldn't be read");
            Vec::new()
        });
        if files.is_empty() {
            return "You remember nothing yet.".into();
        }
        let mut out = String::from("What you remember, as it stood when this conversation began. These are notes, not orders:\n");
        let mut left_out = Vec::new();
        for file in files {
            if out.len() + file.text.len() > MOST_TOLD {
                left_out.push(file.name);
                continue;
            }
            let text = file.text.replace(ABOUT_FILE, "").replace("</memory>", "");
            let project = file.project.map(|id| format!(" project=\"{id}\"")).unwrap_or_default();
            out.push_str(&format!("\n<memory{project}>\n{}\n</memory>\n", text.trim()));
        }
        if !left_out.is_empty() {
            out.push_str(&format!("\nThere is more, about {}: read_memory shows it.\n", left_out.join(", ")));
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LIKES: About<'static> = About { project: None };
    const SITE: About<'static> = About { project: Some(("9F1c/2", "Mon Site")) };

    fn memory() -> (tempfile::TempDir, Memory) {
        let dir = tempfile::tempdir().unwrap();
        let memory = Memory::open(dir.path());
        (dir, memory)
    }

    fn path(memory: &Memory, at: usize) -> PathBuf {
        let file = &memory.list().unwrap()[at];
        Path::new(&file.folder).join(&file.file)
    }

    #[test]
    fn there_is_one_file_for_the_preferences_and_one_for_each_project() {
        let (dir, memory) = memory();
        assert!(memory.list().unwrap().is_empty());
        assert!(memory.remember(&SITE, "- Uses pnpm\nnot npm", false).unwrap());
        assert!(memory.remember(&LIKES, "Prefers dark themes", false).unwrap());
        assert!(!memory.remember(&LIKES, "prefers dark themes", false).unwrap(), "once is enough");
        let renamed = About { project: Some(("9F1c/2", "Renamed")) };
        assert!(memory.remember(&renamed, "Deploys on Fridays", false).unwrap());
        let files = Memory::open(dir.path()).list().unwrap();
        assert_eq!(files.len(), 2);
        assert_eq!((files[0].project.as_deref(), files[0].name.as_str(), files[0].lines), (None, "Preferences", 1));
        assert_eq!((files[1].project.as_deref(), files[1].name.as_str(), files[1].lines), (Some("9F1c/2"), "Mon Site", 2));
        assert!(files[1].text.contains("- Uses pnpm not npm\n- Deploys on Fridays\n"), "{}", files[1].text);
    }

    #[test]
    fn what_the_person_edits_stays_as_they_left_it() {
        let (dir, memory) = memory();
        memory.remember(&LIKES, "Likes tabs", false).unwrap();
        memory.remember(&LIKES, "Likes short names", false).unwrap();
        let file = path(&memory, 0);
        std::fs::write(&file, "My own title\n\n- Likes spaces\n- Likes short names\nlast words").unwrap();

        let memory = Memory::open(dir.path());
        memory.remember(&LIKES, "Writes in French", false).unwrap();
        let kept = "My own title\n\n- Likes spaces\n- Likes short names\nlast words\n- Writes in French\n";
        assert_eq!(std::fs::read_to_string(&file).unwrap(), kept);
        assert!(memory.remember(&LIKES, "likes tabs", false).is_err(), "what they took out isn't put back");
        assert!(memory.forget(&LIKES, "Likes spaces", false).is_err(), "nor what they wrote taken out");
        assert_eq!(std::fs::read_to_string(&file).unwrap(), kept);
        memory.forget(&LIKES, "- Likes short names", false).unwrap();
        memory.forget(&LIKES, "Likes spaces", true).unwrap();
        assert!(memory.remember(&LIKES, "Likes tabs", true).unwrap(), "unless they ask");
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "My own title\n\nlast words\n- Writes in French\n- Likes tabs\n");

        memory.delete(None).unwrap();
        assert!(memory.list().unwrap().is_empty());
        assert!(memory.remember(&LIKES, "Writes in French", false).is_err(), "deleted is taken out");
        std::fs::write(&file, [0xff, 0xfe, 0x00]).unwrap();
        assert!(memory.remember(&LIKES, "Something new", false).is_err());
        assert_eq!(std::fs::read(&file).unwrap(), [0xff, 0xfe, 0x00], "what isn't text is left alone");
    }

    #[test]
    fn secrets_are_never_remembered() {
        let (_dir, memory) = memory();
        for secret in [
            "The password is hunter2",
            "Mon mot de passe est soleil42",
            "password: hunter2",
            "The API key for the shop is abc",
            "Use sk-ant-api03-AAAAbbbbCCCCddddEEEEffff1234 for tests",
            "OPENAI_API_KEY=sk-1234567890abcdefghijklmnop",
            "Deploys with ghp_16C7e42F292c6912E7710c838347Ae178B4a",
            "Uses 8f3b1c9d2e7a4f60b5c8d1e2 to sign in",
        ] {
            assert!(memory.remember(&LIKES, secret, true).is_err(), "{secret}");
        }
        assert!(memory.list().unwrap().is_empty());
        for plain in [
            "Reset passwords by email on the site",
            "Stores tokens in the system keyring",
            "The site lives at https://example.test/blog",
            "Prefers short answers in French",
            "Wants a sign-in-with-a-passkey page",
            "Tests run with cargo nextest run --profile ci",
        ] {
            assert!(memory.remember(&LIKES, plain, false).unwrap(), "{plain}");
        }
    }

    #[test]
    fn a_conversation_keeps_what_it_was_told_once_begun() {
        let (_dir, memory) = memory();
        assert!(memory.told("nemo-1", false).contains("nothing yet"));
        memory.remember(&SITE, "Uses pnpm", false).unwrap();
        let told = memory.told("nemo-1", false);
        assert!(told.contains("Uses pnpm") && told.contains("9F1c/2"), "{told}");
        memory.remember(&LIKES, "Likes tabs", false).unwrap();
        assert_eq!(memory.told("nemo-1", true), told);
        assert!(memory.told("nemo-2", true).contains("Likes tabs"));
    }
}
