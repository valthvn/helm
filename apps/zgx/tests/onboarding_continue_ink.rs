use std::path::PathBuf;

use zgx::scene::{Color, NodeId, NodeKind};
use zgx::theme::tok;
use zgx_script::{ScriptHost, Value, testing::TestApp};

fn ui_dir() -> PathBuf {
    std::env::var_os("HELM_ADE_ZGX_TEST_UI")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("ui"))
}

fn ink(app: &TestApp, node: NodeId) -> Option<Color> {
    let scene = app.ui.scene.borrow();
    let mut stack = vec![node];
    while let Some(id) = stack.pop() {
        if let NodeKind::Text { color, .. } = scene.kind(id) {
            return Some(*color);
        }
        stack.extend(scene.children(id).iter().rev().copied());
    }
    None
}

fn words(app: &mut TestApp, name: &str) -> Option<Color> {
    let button = app
        .find(&format!("role:button \"{name}\""))
        .unwrap_or_else(|| panic!("no {name}:\n{}", app.tree()));
    ink(app, button)
}

#[test]
fn the_footer_wears_each_schemes_ink() {
    let looks: [(&'static str, &str, _); 3] = [
        ("welcome", "Get started", tok::TEXT_PRIMARY),
        ("project", "Skip for now", tok::TEXT_SECONDARY),
        ("project", "Back", tok::TEXT_SECONDARY),
    ];
    for (step, word, wanted) in looks {
        let mut app = TestApp::new(|runtime| {
            let host = ScriptHost::new(runtime, ui_dir().join("app.luau"));
            host.shared("onboarding.start", step);
            host.action("appearance", |_| {});
            host
        });
        app.ui.scene.borrow_mut().resize(1205., 705.);
        app.frames(30);
        assert_eq!(app.error(), None, "setup failed to load");
        for scheme in ["light", "dark", "light", "system", "dark", "light"] {
            app.host.set_state("appearance", Value::from(scheme)).expect("the look kept for this computer");
            app.frames(30);
            let theme = app.ui.theme().root().clone();
            assert_eq!(
                words(&mut app, word),
                Some(theme.color_untracked(wanted)),
                "after {scheme}: the words of {word} in the scheme's own ink"
            );
        }
    }
}
