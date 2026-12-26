use zeron_proto::{AccessMode, ApprovalContext, ApprovalKind, ApprovalSubject, UserInputAnswer, UserInputQuestion};

pub const ALLOW: &str = "Yes";
pub const DENY: &str = "No";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Edit,
    Other,
}

/// The answer in read only: no, without bothering the person.
pub const READ_ONLY: &str = "This Task is read only: Helm refuses anything but reading and searching the project.";

pub fn allowed_without_asking(access: AccessMode, action: Action) -> bool {
    match access {
        AccessMode::FullAccess => true,
        AccessMode::AutoAcceptEdits => action == Action::Edit,
        AccessMode::Auto | AccessMode::Supervised | AccessMode::ReadOnly => false,
    }
}

pub fn question(header: impl Into<String>, question: impl Into<String>) -> UserInputQuestion {
    UserInputQuestion {
        context: None,
        subject: None,
        note: None,
        id: uuid::Uuid::new_v4().to_string(),
        header: header.into(),
        question: question.into(),
        options: vec![ALLOW.into(), DENY.into()],
        multi_select: false,
        prefill: None,
        multiline: false,
    }
}

pub fn approved(question: &UserInputQuestion, answers: &[UserInputAnswer]) -> bool {
    answers.iter().any(|a| {
        a.question_id == question.id && a.labels.iter().any(|l| l.eq_ignore_ascii_case(ALLOW))
    })
}

fn about(mut question: UserInputQuestion, kind: ApprovalKind, target: &str) -> UserInputQuestion {
    question.subject = (!target.is_empty()).then(|| ApprovalSubject { kind, target: target.to_owned(), content: None });
    question
}

/// The same request, with why the agent wants it and where it runs, when it says so.
pub fn because(mut question: UserInputQuestion, reason: Option<&str>, cwd: Option<&str>) -> UserInputQuestion {
    let said = |text: Option<&str>| text.map(str::trim).filter(|t| !t.is_empty()).map(str::to_owned);
    let context = ApprovalContext { reason: said(reason), cwd: said(cwd) };
    question.context = (context != ApprovalContext::default()).then_some(context);
    question
}

/// Why a request came back without a yes, in words for the agent.
pub fn denial(answers: &[UserInputAnswer]) -> &'static str {
    if answers.is_empty() {
        "Nobody was there to allow this, so Helm refused it. It isn't the person's own answer. Don't look for another way: \
         do what you still can, then say what you needed."
    } else {
        "The user did not allow this."
    }
}

/// Something that leaves the computer or can't be taken back, for an agent acting through a connected service: always
/// put to the person, with exactly who it goes to and what it says.
pub fn act(agent: &str, kind: ApprovalKind, target: &str, content: &str) -> UserInputQuestion {
    let verb = match kind {
        ApprovalKind::Publish => "publish to",
        ApprovalKind::Delete => "delete",
        ApprovalKind::Pay => "pay",
        _ => "send to",
    };
    let shown = if content.is_empty() { String::new() } else { format!("\n\n{content}\n\n") };
    let mut asked = question("Approve action", format!("{agent} wants to {verb} {target}. {shown}Allow it?"));
    asked.subject = Some(ApprovalSubject {
        kind,
        target: target.to_owned(),
        content: (!content.is_empty()).then(|| content.to_owned()),
    });
    asked
}

pub fn command(agent: &str, command: &str) -> UserInputQuestion {
    let command = command.trim();
    let asked = question(
        "Approve command",
        if command.is_empty() {
            format!("{agent} wants to run a command. Allow it?")
        } else {
            format!("{agent} wants to run `{command}`. Allow it?")
        },
    );
    about(asked, ApprovalKind::Command, command)
}

pub fn edit(agent: &str, paths: &[&str]) -> UserInputQuestion {
    let asked = question(
        "Approve file change",
        if paths.is_empty() {
            format!("{agent} wants to modify files. Allow it?")
        } else {
            format!("{agent} wants to modify {}. Allow it?", paths.join(", "))
        },
    );
    about(asked, ApprovalKind::Edit, &paths.join(", "))
}

pub fn tool(agent: &str, tool: &str, detail: Option<&str>) -> UserInputQuestion {
    let detail = detail
        .map(str::trim)
        .filter(|d| !d.is_empty())
        .map(|d| format!(" ({d})"))
        .unwrap_or_default();
    question(
        "Approve tool",
        format!("{agent} wants to use {tool}{detail}. Allow it?"),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn modes_cover_what_they_say() {
        use AccessMode::*;
        assert!(allowed_without_asking(FullAccess, Action::Other));
        assert!(allowed_without_asking(AutoAcceptEdits, Action::Edit));
        assert!(!allowed_without_asking(AutoAcceptEdits, Action::Other));
        assert!(!allowed_without_asking(Supervised, Action::Edit));
    }

    #[test]
    fn only_an_explicit_yes_approves() {
        let q = command("Muse", "cargo test");
        assert_eq!(q.question, "Muse wants to run `cargo test`. Allow it?");
        let answer = |labels: &[&str]| {
            vec![UserInputAnswer {
                question_id: q.id.clone(),
                labels: labels.iter().map(|l| l.to_string()).collect(),
            }]
        };
        assert!(approved(&q, &answer(&["Yes"])));
        assert!(!approved(&q, &answer(&["No"])));
        assert!(!approved(&q, &answer(&["sure, go ahead"])));
        assert!(!approved(&q, &[]));
    }

    #[test]
    fn a_request_says_what_it_is_about_or_isnt_for_the_whole_task() {
        use zeron_proto::{ALLOW_FOR_TASK, AskState, ask_state, is_approval, needs_click};
        let answer = |q: &UserInputQuestion, label: &str| {
            vec![UserInputAnswer { question_id: q.id.clone(), labels: vec![label.into()] }]
        };
        let test = command("Codex", " cargo test ");
        assert_eq!(test.subject.as_ref().unwrap().target, "cargo test");
        for q in [test.clone(), edit("Codex", &["a.rs"])] {
            assert_eq!(ask_state(&[q.clone()], &answer(&q, ALLOW_FOR_TASK)), AskState::AcceptedForTask);
            assert!(!needs_click(&[q]));
        }
        let told = because(test.clone(), Some(" Check the retries "), Some(""));
        assert_eq!(told.context.as_ref().unwrap().reason.as_deref(), Some("Check the retries"));
        assert_eq!((told.context.unwrap().cwd, told.subject), (None, test.subject.clone()), "its reason is no part of what is allowed");
        assert_eq!(because(test.clone(), None, Some("  ")), test);
        let mail = act("Scout", ApprovalKind::Send, "ana@example.com", "Hello");
        assert!(is_approval(&[mail.clone()]));
        assert!(mail.question.contains("ana@example.com") && mail.question.contains("Hello"));
        for q in [command("Codex", ""), edit("Codex", &[]), tool("Codex", "Fetch", None), mail] {
            assert_eq!(ask_state(&[q.clone()], &answer(&q, ALLOW_FOR_TASK)), AskState::Refused);
            assert!(needs_click(&[q]));
        }
        for risky in ["git push origin main", "rm -rf build", "cd x && npm publish"] {
            assert!(needs_click(&[command("Codex", risky)]), "{risky}");
        }
    }
}
