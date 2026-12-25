use zeron_theme::CustomThemeLibrary;
pub use zeron_theme::catalog::{Choice, chosen, choice_of, find_builtin, save_choice};
use zeron_theme::catalog::describe;
use zgx_desktop::WindowContext;
use zgx_script::ScriptHost;

use crate::plugins::json_value;

/// Helm has one look, light and dark: whatever theme was chosen before is no longer worn.
pub fn install(_cx: &mut WindowContext, host: &ScriptHost) {
    let own = describe(&CustomThemeLibrary::default(), &[], &Choice::default(), None);
    host.shared("themes.library", json_value(&own));
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::{Path, PathBuf};
    use serde_json::{Value as Json, json};
    use zgx_script::Value;
    use zeron_theme::ThemeVariant;
    use zeron_theme::catalog::{Builtin, Palette, builtin, legibility};

    fn palette(v: &ThemeVariant, entry: &str) -> Json {
        let kind = if v.appearance.is_dark() { "dark" } else { "light" };
        Palette::of(v).to_json(Some((&v.id, &v.name, kind, entry)))
    }

    use zeron_theme::Color;
    use zgx_script::testing::TestApp;

    const ROLES: &[&str] = &[
        "zeron.window", "background", "glass.tint", "popover.bg", "surface.sunken", "surface.base", "surface.raised", "surface.overlay",
        "text.primary", "text.secondary", "text.tertiary", "text.disabled", "border", "border.subtle", "border.strong", "zeron.edge",
        "hover", "pressed", "selection", "selection.item", "focus.ring", "accent", "accent.hover", "accent.text", "zeron.accents.default",
        "danger", "warning", "success", "info", "zeron.selected.flat.bg", "zeron.selected.bg", "zeron.menu.tint", "zeron.menu.solid",
        "zeron.composer.tint", "zeron.composer.solid", "zeron.composer.edge", "zeron.island.tint", "zeron.panel.tint", "zeron.field.glass",
        "zeron.field.glass_hover",
        "zeron.sidebar.tint", "zeron.tab.selected", "zeron.tab.hover", "zeron.settings.tint", "zeron.settings.note", "zeron.settings.comment",
        "zeron.bar.ink", "zeron.bar.hover", "zeron.bar.pressed", "caption.pressed", "zeron.primary.bg", "zeron.primary.text",
        "zeron.destructive.bg", "zeron.destructive.text", "zeron.diff.added", "zeron.diff.removed", "zeron.git.modified",
        "zeron.git.added", "zeron.git.deleted", "zeron.pr.open", "zeron.pr.merged", "zeron.status.approval", "zeron.status.dot.done",
        "zeron.status.failed", "zeron.tone.accent.ink", "zeron.tone.danger.ink", "zeron.tone.success.ink", "zeron.tone.warning.ink",
        "zeron.tone.info.ink", "zeron.visual.series.teal",
    ];
    const SYNTAX_ROLES: &[&str] = &[
        "text", "keyword", "string", "escape", "regex", "number", "constant", "comment", "function", "macro", "type", "variable",
        "property", "attribute", "label", "operator", "punctuation", "tag", "heading", "link", "url", "emphasis", "strong", "quote",
        "inserted", "deleted", "hunk", "meta",
    ];
    const QUIET: &[&str] = &["comment", "url", "punctuation"];

    fn ui() -> PathBuf {
        std::env::var_os("HELM_ADE_ZGX_TEST_UI").map(PathBuf::from).unwrap_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("ui"))
    }

    struct Rig {
        app: TestApp,
    }

    impl Rig {
        fn new() -> Self {
            let entry = ui().join("theme_check_fixture.luau");
            let app = TestApp::new(|runtime| ScriptHost::new(runtime, entry));
            app.frames(4);
            let keys: Vec<Json> = ROLES.iter().map(|k| json!(k)).chain(SYNTAX_ROLES.iter().map(|k| json!(format!("zeron.syntax.{k}")))).collect();
            app.host.shared("theme_check.keys", Value::Nil).set(json_value(&Json::Array(keys)));
            Rig { app }
        }

        fn run(&self, command: &str) -> Json {
            assert!(self.app.host.run_command(command), "no command {command}");
            self.app.frames(3);
            assert!(self.app.host.run_command("read"));
            self.app.frames(2);
            crate::plugins::value_json(&self.app.host.shared("theme_check.report", Value::Nil).signal().with_untracked(Value::clone))
        }

        fn wear(&self, slots: &Json, kind: &str) -> Json {
            self.app.host.shared("theme_check.slots", Value::Nil).set(json_value(slots));
            self.app.host.shared("theme_check.kind", Value::Nil).set(Value::from(kind));
            self.run("wear")
        }
    }

    fn color(value: &Json) -> Color {
        let text = value.as_str().unwrap_or_else(|| panic!("not a colour: {value}"));
        text.parse().unwrap_or_else(|_| panic!("not a colour: {text}"))
    }

    fn same(a: &str, b: &str) -> bool {
        let norm = |s: &str| {
            let s = s.to_ascii_lowercase();
            if s.len() == 9 && s.ends_with("ff") { s[..7].to_string() } else { s }
        };
        norm(a) == norm(b)
    }

    fn slots_of(theme: &Builtin) -> Json {
        let mut out = json!({});
        for v in &theme.variants {
            out[if v.appearance.is_dark() { "dark" } else { "light" }] = palette(v, &theme.id);
        }
        out
    }

    #[test]
    fn every_theme_sets_every_role_and_reads() {
        let rig = Rig::new();
        let mut worn = 0;
        let mut fixes = Vec::new();
        let mut failures = Vec::new();
        for theme in builtin().into_iter().filter(|b| b.id != "zeron") {
            let slots = slots_of(&theme);
            for v in &theme.variants {
                let kind = if v.appearance.is_dark() { "dark" } else { "light" };
                let report = rig.wear(&slots, kind);
                let what = format!("{} ({kind})", v.name);
                assert_eq!(report["current"], format!("theme-{kind}"), "{what}: {report}");
                worn += 1;
                let resolved = &report["resolved"];
                let written = report["written"].as_object().unwrap_or_else(|| panic!("{what}: nothing written: {report}"));
                for role in ROLES.iter().map(|r| r.to_string()).chain(SYNTAX_ROLES.iter().map(|s| format!("zeron.syntax.{s}"))) {
                    if !written.contains_key(&role) {
                        failures.push(format!("{what}: {role} isn't set"));
                    }
                }
                for (role, value) in written {
                    let got = resolved[role].as_str().unwrap_or("");
                    if got.is_empty() {
                        failures.push(format!("{what}: {role} doesn't resolve"));
                    } else if let Some(hex) = value.as_str().filter(|s| s.starts_with('#'))
                        && !same(hex, got)
                    {
                        failures.push(format!("{what}: {role} wrote {hex}, resolves {got}"));
                    }
                }
                let accent = color(&resolved["accent"]);
                let ring = color(&resolved["focus.ring"]);
                if (ring.r, ring.g, ring.b) != (accent.r, accent.g, accent.b) {
                    failures.push(format!("{what}: the focus ring isn't the accent's"));
                }
                let window = color(&resolved["zeron.window"]);
                let menu = color(&resolved["zeron.menu.solid"]);
                let mut check = |role: &str, on: Color, min: f32| {
                    let c = color(&resolved[role]).contrast(on);
                    if c < min - 0.01 {
                        failures.push(format!("{what}: {role} reads {c:.2}:1 (wants {min})"));
                    }
                };
                for under in [window, menu] {
                    check("text.primary", under, 4.5);
                    check("text.secondary", under, 4.5);
                    check("text.tertiary", under, 3.0);
                }
                check("accent", window, 3.0);
                for role in [
                    "zeron.diff.added", "zeron.diff.removed", "zeron.git.modified", "zeron.git.added", "zeron.git.deleted",
                    "zeron.pr.open", "zeron.pr.merged", "zeron.status.approval", "zeron.status.failed", "zeron.status.dot.done",
                    "zeron.tone.accent.ink", "zeron.tone.danger.ink", "zeron.tone.success.ink", "zeron.tone.warning.ink", "zeron.tone.info.ink",
                ] {
                    check(role, window, 4.5);
                }
                for s in SYNTAX_ROLES {
                    check(&format!("zeron.syntax.{s}"), window, if QUIET.contains(s) { 3.0 } else { 4.5 });
                }
                check("zeron.primary.text", color(&resolved["zeron.primary.bg"]), 4.5);
                check("accent.text", accent, 3.0);
                check("zeron.destructive.text", color(&resolved["zeron.destructive.bg"]), 3.0);
                for under in [window, menu] {
                    check("terminal.foreground", under, 4.5);
                    for n in 0..16 {
                        let dim = if kind == "dark" { n == 0 || n == 8 } else { n == 7 || n == 15 };
                        check(&format!("terminal.ansi.{n}"), under, if dim { 3.0 } else { 4.5 });
                    }
                }
                let said: std::collections::BTreeSet<String> = legibility(&Palette::of(v), kind).iter().map(|f| format!("{} {} → {}", f.role, f.from, f.to)).collect();
                let moved: std::collections::BTreeSet<String> = report["fixes"].as_array().into_iter().flatten().map(|f| format!("{} {} → {}", f["role"].as_str().unwrap_or(""), f["from"].as_str().unwrap_or(""), f["to"].as_str().unwrap_or(""))).collect();
                if said != moved {
                    failures.push(format!("{what}: the window moved {moved:?}, catalog::legibility says {said:?}"));
                }
                for fix in report["fixes"].as_array().into_iter().flatten() {
                    fixes.push(format!("{what}: {} {} → {} (to {}:1)", fix["role"].as_str().unwrap_or(""), fix["from"].as_str().unwrap_or(""), fix["to"].as_str().unwrap_or(""), fix["min"]));
                }
            }
        }
        let variants: usize = builtin().iter().filter(|b| b.id != "zeron").map(|b| b.variants.len()).sum();
        assert_eq!(worn, variants);
        eprintln!("{} inks moved to stay legible:\n{}", fixes.len(), fixes.join("\n"));
        if let Some(path) = std::env::var_os("ZGX_THEME_FIXES") {
            let _ = std::fs::write(path, fixes.join("\n"));
        }
        assert!(failures.is_empty(), "{} failures:\n{}", failures.len(), failures.join("\n"));
    }

    #[test]
    fn each_scheme_wears_its_own_slot_and_an_empty_one_is_zeron_s() {
        let rig = Rig::new();
        let zeron = rig.wear(&json!({}), "dark");
        assert_eq!(zeron["names"], json!({ "dark": "theme-dark", "light": "theme-light" }), "the names never change");
        let slots = json!({ "light": palette(find_builtin("gruvbox").unwrap().variant(false).unwrap(), "gruvbox"),
                            "dark": palette(find_builtin("tokyo-night").unwrap().variant(true).unwrap(), "tokyo-night") });
        let light = rig.wear(&slots, "light");
        assert!(same(light["resolved"]["zeron.window"].as_str().unwrap(), "#fbf1c7"), "{}", light["resolved"]["zeron.window"]);
        let dark = rig.wear(&slots, "dark");
        assert!(same(dark["resolved"]["zeron.window"].as_str().unwrap(), "#1a1b26"));
        let dracula = rig.wear(&slots_of(&find_builtin("dracula").unwrap()), "light");
        assert_eq!(dracula["current"], "theme-light");
        let own_light = rig.wear(&json!({}), "light");
        assert_eq!(dracula["asked"], own_light["asked"], "an empty slot is Helm's");
        assert_ne!(rig.wear(&slots_of(&find_builtin("dracula").unwrap()), "dark")["asked"], zeron["asked"]);
    }

    fn terminal_colors(rig: &Rig) -> (Option<String>, Vec<Option<String>>) {
        let colors = zgx::terminal::TerminalColors::of(rig.app.ui.theme().root());
        let hex = |c: Option<zgx::scene::Color>| c.map(|zgx::scene::Color(r, g, b, _)| format!("#{r:02x}{g:02x}{b:02x}"));
        (hex(colors.foreground), colors.ansi.iter().map(|c| hex(*c)).collect())
    }

    #[test]
    fn zeron_s_own_themes_give_the_terminal_their_colours_dark_light_dark() {
        let rig = Rig::new();
        let zeron = builtin().into_iter().find(|b| b.id == "zeron").expect("Helm's own themes");
        let list: Vec<Json> = zeron.variants.iter().map(|v| palette(v, "zeron")).collect();
        rig.app
            .host
            .shared("themes.library", Value::Nil)
            .set(json_value(&json!({ "state": "ready", "list": list, "entries": [], "chosen": {} })));
        let mut seen = Vec::new();
        for kind in ["dark", "light", "dark"] {
            let report = rig.wear(&json!({}), kind);
            assert_eq!(report["current"], format!("theme-{kind}"));
            let v = zeron.variant(kind == "dark").unwrap();
            let window = v.colors.background;
            let (foreground, ansi) = terminal_colors(&rig);
            let foreground = foreground.unwrap_or_else(|| panic!("{kind}: no terminal text colour"));
            assert!(same(&foreground, &v.colors.text.to_string()), "{kind}: the terminal's text is the theme's: {foreground}");
            for (n, c) in ansi.iter().enumerate() {
                let c = c.as_ref().unwrap_or_else(|| panic!("{kind}: terminal.ansi.{n} unset"));
                let dim = if kind == "dark" { n == 0 || n == 8 } else { n == 7 || n == 15 };
                let reads = color(&json!(c)).contrast(window);
                assert!(reads >= if dim { 2.99 } else { 4.49 }, "{kind}: terminal.ansi.{n} {c} reads {reads:.2}:1 on {window}");
            }
            seen.push(foreground);
        }
        assert_ne!(seen[0], seen[1], "light's terminal text isn't dark's");
        assert_eq!(seen[0], seen[2], "back in dark, dark's again");
    }

    #[test]
    fn wearing_a_theme_and_going_back_restores_zeron_s_colours() {
        let rig = Rig::new();
        for kind in ["dark", "light"] {
            let before = rig.wear(&json!({}), kind);
            let theme = rig.wear(&slots_of(&find_builtin("github").unwrap()), kind);
            assert_ne!(theme["asked"]["text.primary"], before["asked"]["text.primary"], "GitHub's text isn't Helm's");
            assert_ne!(theme["asked"]["zeron.syntax.keyword"], before["asked"]["zeron.syntax.keyword"]);
            let after = rig.wear(&json!({}), kind);
            assert_eq!(after["asked"], before["asked"], "every role back as Helm's ({kind})");
        }
    }

    #[test]
    fn a_field_on_dark_glass_is_a_wash_the_glass_shows_through() {
        let rig = Rig::new();
        let mut worn = vec![("Helm".to_string(), rig.wear(&json!({}), "dark"))];
        for theme in builtin().into_iter().filter(|b| b.id != "zeron") {
            if let Some(v) = theme.variant(true) {
                worn.push((v.name.clone(), rig.wear(&slots_of(&theme), "dark")));
            }
        }
        for (what, report) in &worn {
            let rest = color(&report["asked"]["zeron.field.glass"]);
            let hover = color(&report["asked"]["zeron.field.glass_hover"]);
            for (state, c) in [("rest", rest), ("hover", hover)] {
                assert!(c.a <= 0x20, "{what}: a field on glass ({state}) is a wash, not a slab: {c}");
                let ink = (c.r as u32 + c.g as u32 + c.b as u32) / 3;
                assert!(ink >= 0x80, "{what}: a field on glass ({state}) is a wash of the light ink: {c}");
            }
            assert!(hover.a > rest.a, "{what}: it lifts under the pointer: {rest} → {hover}");
        }
        assert!(same(&color(&worn[0].1["asked"]["zeron.field.glass"]).to_string(), "#ffffff05"));
        let light = rig.wear(&json!({}), "light");
        assert!(same(&color(&light["asked"]["zeron.field.glass"]).to_string(), "#ffffff59"), "light's field on glass as it was");
        assert!(same(&color(&light["asked"]["zeron.field.glass_hover"]).to_string(), "#ffffffcc"));
    }
}
