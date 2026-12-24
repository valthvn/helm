//! Technical words put right after recognition: speech models write "git hub" or "J-Hub" for GitHub. A word is replaced
//! only by one that is known, or that the person added in Settings → Voice.

use std::sync::{Mutex, PoisonError};

/// Each known word, then what else it is heard as. A word is also found when it is only cut, joined or cased otherwise.
const KNOWN: &[&[&str]] = &[
    &[
        "GitHub",
        "g hub",
        "j hub",
        "jit hub",
        "gite hub",
        "guit hub",
        "guitte hub",
        "gid hub",
    ],
    &["GitLab", "guit lab", "gite lab", "jit lab"],
    &[
        "pull request",
        "poule request",
        "pool request",
        "poul request",
        "pull requeste",
        "poule requeste",
        "pull requête",
    ],
    &[
        "Claude Code",
        "cloud code",
        "cloud de code",
        "clo de code",
        "clos de code",
        "clode code",
        "claude côde",
        "clôde code",
    ],
    &["Codex", "code ex", "code x", "co dex", "codexe", "kodex"],
    &["TypeScript", "taille script", "type scripte"],
    &["JavaScript", "java scripte"],
    &["Next.js", "next js", "next j s"],
    &["Node.js", "node js", "node j s"],
    &["VS Code", "v s code", "vécode"],
    &["README", "read me", "ride me", "rid mi"],
    &["localhost", "local host", "local hoste"],
    &["backend", "back end", "bac end", "bakend"],
    &["frontend", "front end", "front hand", "fronte end"],
    &["PostgreSQL", "postgre sql", "postgres ql", "postsql"],
    &["Dockerfile", "docker file"],
    &["npm"],
    &["API", "a p i"],
    &["JSON", "djason"],
    &["Nemo", "némo"],
];
/// Written the same with a capital or not, these say something else.
const PLAIN: &[&str] = &["read me", "ride me", "front hand"];

struct Entry<'a> {
    word: &'a str,
    /// As words in small letters.
    heard: Vec<Vec<String>>,
    /// Joined, for "git hub" as for "git-hub".
    joined: String,
    /// Added by the person: found by its sound too.
    by_sound: Option<String>,
}

/// Small letters and figures, without accents, a space for the rest.
fn plain(text: &str) -> String {
    (text.chars().flat_map(char::to_lowercase))
        .map(|c| match c {
            'à' | 'â' | 'ä' | 'á' => 'a',
            'é' | 'è' | 'ê' | 'ë' => 'e',
            'î' | 'ï' | 'í' => 'i',
            'ô' | 'ö' | 'ó' => 'o',
            'ù' | 'û' | 'ü' | 'ú' => 'u',
            'ç' => 'c',
            c if c.is_alphanumeric() => c,
            _ => ' ',
        })
        .collect()
}
fn split(text: &str) -> Vec<String> {
    plain(text).split_whitespace().map(str::to_owned).collect()
}

/// Close to how it sounds, in French or English: the same for "zéron", "zeron" and "zerron".
fn sound(joined: &str) -> String {
    let mut text = joined.to_owned();
    for (from, to) in [
        ("eaux", "o"),
        ("eau", "o"),
        ("aux", "o"),
        ("au", "o"),
        ("ph", "f"),
        ("qu", "k"),
        ("ck", "k"),
        ("ch", "k"),
        ("ou", "u"),
        ("oo", "u"),
        ("ai", "e"),
        ("ei", "e"),
        ("ee", "i"),
        ("ie", "i"),
        ("th", "t"),
        ("gh", "g"),
        ("sh", "k"),
        ("ce", "se"),
        ("ci", "si"),
        ("c", "k"),
        ("q", "k"),
        ("w", "v"),
        ("y", "i"),
        ("z", "s"),
        ("x", "ks"),
        ("h", ""),
    ] {
        text = text.replace(from, to);
    }
    let mut out = String::new();
    for c in text.chars() {
        if !out.ends_with(c) {
            out.push(c);
        }
    }
    // Endings that French doesn't say.
    while out.len() > 3 && out.ends_with(['e', 's', 't', 'd']) {
        out.pop();
    }
    out
}

/// One word on each line, with what it is heard as after an equals sign if need be: `Zeron = zéro rond, zeronne`.
fn added(lines: &str) -> Vec<Vec<String>> {
    lines
        .lines()
        .filter_map(|line| {
            let (word, heard) = line.split_once('=').unwrap_or((line, ""));
            let mut entry = vec![word.trim().to_owned()];
            entry.extend(heard.split(',').map(|h| h.trim().to_owned()));
            entry.retain(|part| !split(part).is_empty());
            (!split(word).is_empty()).then_some(entry)
        })
        .collect()
}

/// The same words, or all of them written as one: "cloudcode" for "cloud code". A short one
/// could be an ordinary word.
fn is_heard(heard: &[String], group: &[&str]) -> bool {
    heard.iter().eq(group.iter())
        || matches!(group, [one] if one.len() > 6 && *one == heard.concat())
}

/// `text` with the words that are known, and those the person `added`, as they are written.
fn correct(text: &str, added: &[Vec<String>]) -> String {
    let entry = |word: &'_ str, heard: Vec<Vec<String>>, own: bool| {
        let joined = split(word).concat();
        let sound = sound(&joined);
        // A short word sounds like too many others.
        (heard, joined, (own && sound.len() > 3).then_some(sound))
    };
    let mut entries: Vec<Entry> = Vec::new();
    for own in added {
        let (heard, joined, by_sound) =
            entry(&own[0], own[1..].iter().map(|h| split(h)).collect(), true);
        entries.push(Entry {
            word: &own[0],
            heard,
            joined,
            by_sound,
        });
    }
    for known in KNOWN {
        let heard = known[1..]
            .iter()
            .filter(|h| !PLAIN.contains(h))
            .map(|h| split(h))
            .collect();
        let (heard, joined, by_sound) = entry(known[0], heard, false);
        entries.push(Entry {
            word: known[0],
            heard,
            joined,
            by_sound,
        });
    }

    // Where each word is in the text, and as it is compared. One with an apostrophe or a hyphen is several.
    let mut words: Vec<(std::ops::Range<usize>, String)> = Vec::new();
    for (at, c) in text.char_indices() {
        let end = at + c.len_utf8();
        if !c.is_alphanumeric() {
            continue;
        }
        match words.last_mut() {
            Some((place, _)) if place.end == at => place.end = end,
            _ => words.push((at..end, String::new())),
        }
    }
    for (place, word) in &mut words {
        *word = plain(&text[place.clone()]);
    }
    // Words of one group are on one sentence: nothing but a space, a hyphen or a full stop inside a name is between them.
    let together = |a: usize| {
        let between = &text[words[a].0.end..words[a + 1].0.start];
        matches!(between, " " | "-" | "." | "_" | "'" | "’")
    };

    let mut out = String::new();
    let (mut done, mut at) = (0, 0);
    while at < words.len() {
        let mut most = 1;
        while most < 4 && at + most < words.len() && together(at + most - 1) {
            most += 1;
        }
        let found = (1..=most).rev().find_map(|n| {
            let group: Vec<&str> = words[at..at + n].iter().map(|(_, w)| w.as_str()).collect();
            let joined = group.concat();
            let place = words[at].0.start..words[at + n - 1].0.end;
            let plain_words = PLAIN.contains(&group.join(" ").as_str());
            (entries.iter())
                .find(|e| {
                    (e.joined == joined && !plain_words)
                        || e.heard.iter().any(|h| is_heard(h, &group))
                        || e.by_sound.as_ref().is_some_and(|s| *s == sound(&joined))
                })
                .map(|e| (e.word, place, n))
        });
        let Some((word, place, n)) = found else {
            at += 1;
            continue;
        };
        out.push_str(&text[done..place.start]);
        out.push_str(word);
        done = place.end;
        at += n;
    }
    out.push_str(&text[done..]);
    out
}

static ADDED: Mutex<Vec<Vec<String>>> = Mutex::new(Vec::new());

/// The words the person added, one on each line: see `added`.
pub fn add(lines: &str) {
    *ADDED.lock().unwrap_or_else(PoisonError::into_inner) = added(lines);
}

/// `text` with the technical words, and those the person added, put right.
pub fn put_right(text: &str) -> String {
    correct(text, &ADDED.lock().unwrap_or_else(PoisonError::into_inner))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn right(text: &str) -> String {
        correct(
            text,
            &added("Zeron = zéro rond\nBoulangerie Martin\nKubernetes"),
        )
    }

    #[test]
    fn technical_words_are_written_as_they_should_be() {
        for (heard, wanted) in [
            ("Pousse le site sur J-Hub.", "Pousse le site sur GitHub."),
            (
                "Ouvre une poule request sur git hub, vite.",
                "Ouvre une pull request sur GitHub, vite.",
            ),
            (
                "Open a pull request on Github.",
                "Open a pull request on GitHub.",
            ),
            ("Lance cloud code et code x.", "Lance Claude Code et Codex."),
            (
                "Écris-le en type script avec next js.",
                "Écris-le en TypeScript avec Next.js.",
            ),
            ("Regarde l'api du back-end.", "Regarde l'API du backend."),
            ("Némo, range le port.", "Nemo, range le port."),
            ("Demande à Cloudcode.", "Demande à Claude Code."),
        ] {
            assert_eq!(right(heard), wanted);
        }
    }

    #[test]
    fn ordinary_words_are_left_alone() {
        for text in [
            "Read me the last message.",
            "Le comité a rangé le port, et j'habite ici.",
            "I like clouds. Code is fine.",
            "Il reste zéro ronds dans le code : exact.",
            "",
            "C'est x fois mieux… « voilà » !",
        ] {
            assert_eq!(right(text), text);
        }
    }

    #[test]
    fn the_persons_own_words_are_found_by_what_they_are_heard_as_and_by_their_sound() {
        assert_eq!(right("Où en est zéro rond ?"), "Où en est Zeron ?");
        assert_eq!(
            right("Lance zerron sur cubernetes."),
            "Lance Zeron sur Kubernetes."
        );
        assert_eq!(
            right("le site de la boulangeri martin"),
            "le site de la Boulangerie Martin"
        );
        assert_eq!(added("\n = rien\nHelm = , elme ,"), [["Helm", "elme"]]);
    }
}
