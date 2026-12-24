//! Pages written by an agent, for the person to look at. Each has an address of its own and is shown inside a frame that
//! can run its scripts and nothing else: no network, no storage, no other page, no file.

use std::{
    collections::VecDeque,
    sync::{Arc, Mutex, PoisonError},
};

pub const LARGEST: usize = 512 * 1024;
const KEPT: usize = 32;
const PREFIX: &str = "page-";
const SUFFIX: &str = ".shown.localhost";

/// The frame's own page: nothing but the frame, which can only ever hold this address.
const OUTER_POLICY: &str = "default-src 'none'; style-src 'unsafe-inline'; frame-src 'self'; base-uri 'none'; \
                            form-action 'none'; frame-ancestors 'none'";
/// `sandbox` holds even when the page is opened without its frame.
const INNER_POLICY: &str = "sandbox allow-scripts; default-src 'none'; script-src 'unsafe-inline'; \
                            style-src 'unsafe-inline'; img-src data: blob:; font-src data:; media-src data: blob:; \
                            base-uri 'none'; form-action 'none'";

struct Page {
    id: String,
    title: String,
    html: String,
}

#[derive(Clone, Default)]
pub struct Pages(Arc<Mutex<VecDeque<Page>>>);

fn escaped(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

impl Pages {
    /// Keeps a page and answers its host name. The oldest is let go once there are too many.
    pub fn add(&self, title: &str, html: String) -> anyhow::Result<String> {
        anyhow::ensure!(!html.trim().is_empty(), "the page is empty");
        anyhow::ensure!(html.len() <= LARGEST, "the page is too large: {} KB at most", LARGEST / 1024);
        let id = uuid::Uuid::new_v4().simple().to_string();
        let mut pages = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        if pages.len() == KEPT {
            pages.pop_front();
        }
        let host = format!("{PREFIX}{id}{SUFFIX}");
        pages.push_back(Page { id, title: title.to_owned(), html });
        Ok(host)
    }

    pub fn is_page(host: &str) -> bool {
        host.ends_with(SUFFIX)
    }

    /// What `path` of this host is, and the policy it is served under.
    pub(crate) fn read(&self, host: &str, path: &str) -> Option<(String, &'static str)> {
        let id = host.strip_prefix(PREFIX)?.strip_suffix(SUFFIX)?;
        let pages = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        let page = pages.iter().find(|page| page.id == id)?;
        match path {
            "/" => {
                let title = escaped(&page.title);
                Some((
                    format!(
                        "<!doctype html><meta charset=\"utf-8\"><title>{title}</title>\
                         <style>html,body{{margin:0;height:100%}}iframe{{display:block;border:0;width:100%;height:100%}}</style>\
                         <iframe sandbox=\"allow-scripts\" src=\"/page\" title=\"{title}\"></iframe>"
                    ),
                    OUTER_POLICY,
                ))
            }
            "/page" => Some((page.html.clone(), INNER_POLICY)),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_page_is_framed_and_named_and_the_oldest_are_let_go() {
        let pages = Pages::default();
        let host = pages.add("A <b> \"c\"", "<p>hello</p>".into()).unwrap();
        assert!(Pages::is_page(&host) && crate::catalog::valid_hostname(&host), "{host}");
        let (outer, policy) = pages.read(&host, "/").unwrap();
        assert!(outer.contains("<title>A &lt;b&gt; &quot;c&quot;</title>") && !outer.contains("hello"), "{outer}");
        assert!(outer.contains("sandbox=\"allow-scripts\"") && policy.contains("frame-src 'self'"));
        let (inner, policy) = pages.read(&host, "/page").unwrap();
        assert_eq!(inner, "<p>hello</p>");
        assert!(policy.starts_with("sandbox allow-scripts; default-src 'none'"));
        assert!(pages.read(&host, "/other").is_none());
        assert!(pages.add("", " ".into()).is_err());
        assert!(pages.add("", "x".repeat(LARGEST + 1)).is_err());
        for _ in 0..KEPT {
            pages.add("", "x".into()).unwrap();
        }
        assert!(pages.read(&host, "/").is_none());
    }
}
