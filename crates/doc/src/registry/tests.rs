use super::*;
use zeron_proto::{HarnessId, SessionStatus};

fn ts(ms: i64) -> DateTime<Utc> {
    DateTime::from_timestamp_millis(ms).unwrap_or(DateTime::UNIX_EPOCH)
}

fn hlc(ms: i64) -> String {
    encode_hlc(ms, 0, "dev-a")
}

fn hlc_by(ms: i64, device: &str) -> String {
    encode_hlc(ms, 0, device)
}

fn upsert(set: &[(&str, Value)], at: i64) -> RowOp {
    RowOp {
        kind: "chats".into(),
        id: "chat-1".into(),
        op: OpKind::Upsert,
        set: Some(
            set.iter()
                .map(|(k, v)| (k.to_string(), v.clone()))
                .collect(),
        ),
        hlc: hlc(at),
        clocks: None,
    }
}

fn update(set: &[(&str, Value)], hlc: String) -> RowOp {
    RowOp {
        kind: "chats".into(),
        id: "chat-1".into(),
        op: OpKind::Update,
        set: Some(
            set.iter()
                .map(|(k, v)| (k.to_string(), v.clone()))
                .collect(),
        ),
        hlc,
        clocks: None,
    }
}

fn delete(at: i64) -> RowOp {
    RowOp {
        kind: "chats".into(),
        id: "chat-1".into(),
        op: OpKind::Delete,
        set: None,
        hlc: hlc(at),
        clocks: None,
    }
}

fn applied(row: Option<&RegistryRow>, op: &RowOp) -> RegistryRow {
    let (next, changed) = apply_op(row, op);
    assert!(changed, "expected op to change the row");
    next.expect("row after change")
}

#[test]
fn hlc_orders_lexicographically() {
    assert!(hlc(2) > hlc(1));
    assert!(encode_hlc(1, 2, "a") > encode_hlc(1, 1, "a"));
    assert!(encode_hlc(1, 1, "b") > encode_hlc(1, 1, "a"));
    assert!(hlc(10_000) > hlc(999));
}

#[test]
fn hlc_clock_is_monotonic_across_regressions() {
    let mut clock = HlcClock::default();
    let a = clock.next(1_000, "d");
    let b = clock.next(500, "d");
    let c = clock.next(1_000, "d");
    assert!(b > a);
    assert!(c > b);
}

#[test]
fn upsert_creates_update_never_does() {
    let row = applied(None, &upsert(&[("title", json!("hello"))], 1000));
    assert_eq!(row.fields["title"], json!("hello"));
    let (missing, changed) = apply_op(None, &update(&[("title", json!("x"))], hlc(2000)));
    assert!(!changed);
    assert!(missing.is_none());
}

#[test]
fn field_lww_newer_wins_older_and_ties_lose() {
    let row = applied(
        None,
        &upsert(
            &[("title", json!("hello")), ("archived", json!(false))],
            1000,
        ),
    );
    let (_, changed) = apply_op(Some(&row), &update(&[("title", json!("stale"))], hlc(500)));
    assert!(!changed);
    let (_, changed) = apply_op(
        Some(&row),
        &upsert(
            &[("title", json!("hello")), ("archived", json!(false))],
            1000,
        ),
    );
    assert!(!changed);
    let renamed = applied(
        Some(&row),
        &update(&[("title", json!("renamed"))], hlc_by(2000, "dev-b")),
    );
    assert_eq!(renamed.fields["title"], json!("renamed"));
    assert_eq!(renamed.clocks["archived"], hlc(1000));
}

#[test]
fn same_ms_conflicts_settle_by_device_deterministically() {
    let base = applied(None, &upsert(&[("title", json!("hello"))], 1000));
    let from_a = update(&[("title", json!("A"))], hlc_by(5000, "dev-a"));
    let from_b = update(&[("title", json!("B"))], hlc_by(5000, "dev-b"));
    let ab = apply_op(apply_op(Some(&base), &from_a).0.as_ref(), &from_b)
        .0
        .unwrap();
    let ba = apply_op(apply_op(Some(&base), &from_b).0.as_ref(), &from_a)
        .0
        .unwrap();
    assert_eq!(ab.fields["title"], json!("B"));
    assert_eq!(ba.fields["title"], json!("B"));
}

#[test]
fn null_deletes_fields_with_a_clock() {
    let row = applied(
        None,
        &upsert(&[("title", json!("x")), ("name", json!("y"))], 1000),
    );
    let row = applied(Some(&row), &update(&[("name", Value::Null)], hlc(2000)));
    assert!(!row.fields.contains_key("name"));
    assert_eq!(row.clocks["name"], hlc(2000));
    let (_, changed) = apply_op(Some(&row), &update(&[("name", json!("zombie"))], hlc(1500)));
    assert!(!changed);
}

#[test]
fn delete_only_wins_when_causally_newer() {
    let row = applied(None, &upsert(&[("title", json!("hello"))], 1000));
    let (_, changed) = apply_op(Some(&row), &delete(500));
    assert!(!changed);
    let gone = applied(Some(&row), &delete(2000));
    assert!(gone.deleted);
    assert!(gone.fields.is_empty());
    let (_, changed) = apply_op(
        Some(&gone),
        &update(&[("title", json!("ghost"))], hlc(3000)),
    );
    assert!(!changed);
    let (_, changed) = apply_op(Some(&gone), &upsert(&[("title", json!("old"))], 1500));
    assert!(!changed);
    let revived = applied(Some(&gone), &upsert(&[("title", json!("back"))], 4000));
    assert!(!revived.deleted);
    assert_eq!(revived.fields.len(), 1);
    assert_eq!(revived.fields["title"], json!("back"));
}

#[test]
fn delete_on_missing_plants_guard_tombstone() {
    let gone = applied(None, &delete(1000));
    assert!(gone.deleted);
    let (_, changed) = apply_op(Some(&gone), &upsert(&[("title", json!("late"))], 500));
    assert!(!changed);
}

#[test]
fn seed_ops_preserve_original_causality() {
    let row = applied(
        None,
        &upsert(&[("title", json!("old")), ("status", json!("idle"))], 1000),
    );
    let row = applied(
        Some(&row),
        &update(&[("status", json!("working"))], hlc(9000)),
    );
    let seeded = applied(None, &op_of(&row));
    assert_eq!(seeded.fields, row.fields);
    assert_eq!(seeded.clocks, row.clocks);
    let (_, changed) = apply_op(
        Some(&seeded),
        &update(&[("status", json!("errored"))], hlc(5000)),
    );
    assert!(!changed);
    let gone = applied(None, &delete(7000));
    let reseeded = applied(None, &op_of(&gone));
    assert!(reseeded.deleted);
    assert_eq!(reseeded.del_hlc.as_deref(), Some(hlc(7000).as_str()));
}

#[test]
fn wire_shapes_match_the_edge() {
    let op: RowOp = serde_json::from_value(json!({
        "kind": "chats", "id": "chat-1", "op": "upsert",
        "set": {"title": "hi", "gone": null},
        "hlc": "0000000001000-000000-dev-a",
        "clocks": {"title": "0000000002000-000000-dev-b"}
    }))
    .unwrap();
    assert_eq!(op.op, OpKind::Upsert);
    assert_eq!(op.clock_for("title"), "0000000002000-000000-dev-b");
    assert_eq!(op.clock_for("gone"), "0000000001000-000000-dev-a");
    let row: RegistryRow = serde_json::from_value(json!({
        "kind": "chats", "id": "chat-1", "seq": 7, "deleted": false,
        "fields": {"title": "hi"}, "clocks": {"title": "0000000001000-000000-dev-a"}
    }))
    .unwrap();
    assert_eq!(row.seq, 7);
    let back = serde_json::to_value(&row).unwrap();
    assert_eq!(back["delHlc"], Value::Null);
    assert!(back.get("del_hlc").is_none());
    let del: RowOp = serde_json::from_value(json!({
        "kind": "chats", "id": "c", "op": "delete", "hlc": "0000000001000-000000-d"
    }))
    .unwrap();
    assert_eq!(del.op, OpKind::Delete);
}

fn device(id: &str, name: &str) -> Device {
    Device {
        id: id.into(),
        name: name.into(),
        platform: "linux".into(),
        last_seen_at: Some(ts(1_000)),
        created_at: Some(ts(500)),
        version: Some("0.1.0".into()),
        cursor_sdk_version: Some("1.0.31".into()),
        capabilities: Vec::new(),
    }
}

fn chat(id: &str, device_id: &str) -> Chat {
    Chat {
        id: id.into(),
        device_id: device_id.into(),
        title: Some("First chat".into()),
        archived: false,
        cwd: Some("/tmp/repo".into()),
        branch: Some("main".into()),
        checkout_id: None,
        source_context: None,
        config: Some(ChatConfig {
            harness: HarnessId::Mock,
            model: Some("mock-1".into()),
            reasoning: None,
            unrecognized_reasoning: None,
            model_options: Default::default(),
            access: Default::default(),
            plan: false,
        }),
        last_message_preview: None,
        last_message_at: None,
        created_at: ts(2_000),
        harness_session_id: None,
        harness_session_cwd: None,
        harness_session_harness: None,
        parent_chat_id: Some("parent-chat".into()),
        child_kind: None,
        space_id: None,
        last_seen_at: None,
        room_gen: None,
        sleep: None,
    }
}

fn space(id: &str, device_id: &str, path: &str) -> Space {
    Space {
        id: id.into(),
        device_id: device_id.into(),
        path: path.into(),
        name: None,
        git_detected: false,
        git_checked_at: None,
        checkout_id: None,
        repository_id: None,
        github_repo: None,
        icon: None,
        access: None,
        created_at: ts(1_500),
    }
}

fn session(chat_id: &str, device_id: &str, status: SessionStatus) -> Session {
    Session {
        last_completed_turn: None,
        last_turn_outcome: None,
        terminal_activity: None,
        running_subagents: 0,
        background_tasks: Vec::new(),
        chat_id: chat_id.into(),
        device_id: device_id.into(),
        status,
        started_at: Some(ts(3_000)),
        updated_at: ts(3_500),
        waiting: None,
        blocked_on_wait: false,
    }
}

#[test]
fn background_processes_replicate_and_clear() {
    let mut host = RegistryDoc::new("host");
    let mut viewer = RegistryDoc::new("viewer");
    let mut row = session("chat", "host", SessionStatus::Idle);
    row.background_tasks = vec![zeron_proto::BackgroundTask {
        id: "bgsh".into(),
        command: "npm run dev".into(),
        description: Some("Start the dev server".into()),
        started_at: ts(3_100),
    }];
    host.upsert_session(&row).unwrap();
    meet(&mut [&mut host, &mut viewer]);
    assert_eq!(viewer.read_sessions().unwrap(), vec![row.clone()]);

    row.background_tasks.clear();
    row.updated_at = ts(3_600);
    host.upsert_session(&row).unwrap();
    meet(&mut [&mut host, &mut viewer]);
    assert_eq!(viewer.read_sessions().unwrap(), vec![row]);
}

#[test]
fn program_activity_and_native_outcome_survive_replication_and_restart() {
    use zeron_proto::{
        DoneStatus, ProgramInputKind, ProgramState, ProgramStatus, TerminalActivity,
    };
    let now = ts(3_500);
    let mut host = RegistryDoc::new("host");
    let mut viewer = RegistryDoc::new("viewer");
    let mut row = session("chat", "host", SessionStatus::Idle);
    row.last_turn_outcome = Some(zeron_proto::NativeTurnOutcome {
        status: DoneStatus::Interrupted,
        finished_at: now,
        resumes: false,
        out_of_quota: false,
    });
    row.terminal_activity = Some(TerminalActivity {
        terminal_id: "pty".into(),
        updated_at: ts(3_400),
        report: ProgramStatus {
            id: "worker".into(),
            state: ProgramState::Blocked,
            kind: Some(ProgramInputKind::Auth),
            app: Some("demo".into()),
            title: None,
            message: Some("Sign in".into()),
            progress: None,
        },
    });
    host.upsert_session(&row).unwrap();
    meet(&mut [&mut host, &mut viewer]);
    assert_eq!(viewer.read_sessions().unwrap(), vec![row.clone()]);
    let restored = RegistryDoc::from_bytes(&viewer.to_bytes().unwrap(), "viewer").unwrap();
    assert_eq!(restored.read_sessions().unwrap(), vec![row.clone()]);
    row.terminal_activity = None;
    row.last_turn_outcome = Some(zeron_proto::NativeTurnOutcome {
        status: DoneStatus::Completed,
        finished_at: now,
        resumes: false,
        out_of_quota: false,
    });
    host.upsert_session(&row).unwrap();
    meet(&mut [&mut host, &mut viewer]);
    assert_eq!(viewer.read_sessions().unwrap(), vec![row]);
}

/// Everyone gets what the others wrote.
fn meet(docs: &mut [&mut RegistryDoc]) {
    let ops: Vec<RowOp> = (docs.iter())
        .flat_map(|doc| doc.rows.values().flat_map(|rows| rows.values()).map(op_of))
        .collect();
    let mut clock = HlcClock::default();
    docs.iter().for_each(|doc| clock.follow(&doc.clock));
    for doc in docs {
        doc.clock.follow(&clock);
        doc.apply_ops(ops.clone());
    }
}

#[test]
fn rows_round_trip_and_upsert_refreshes() {
    let mut doc = RegistryDoc::new("dev-a");
    let mut device = device("dev-a", "laptop");
    device.capabilities = vec![zeron_proto::capabilities::MESSAGE_QUEUE_V1.into()];
    doc.upsert_device(&device).unwrap();
    doc.upsert_chat(&chat("chat-1", "dev-a")).unwrap();
    doc.upsert_session(&session("chat-1", "dev-a", SessionStatus::Working))
        .unwrap();

    let state = doc.read_all().unwrap();
    assert_eq!(state.devices, vec![device]);
    assert_eq!(state.chats, vec![chat("chat-1", "dev-a")]);
    assert_eq!(
        state.sessions,
        vec![session("chat-1", "dev-a", SessionStatus::Working)]
    );

    let mut updated = chat("chat-1", "dev-a");
    updated.title = None;
    updated.last_message_preview = Some("hello".into());
    updated.last_message_at = Some(ts(9_000));
    doc.upsert_chat(&updated).unwrap();
    let chats = doc.read_chats().unwrap();
    assert_eq!(chats.len(), 1);
    assert_eq!(chats[0].title, None);
    assert_eq!(chats[0].last_message_preview.as_deref(), Some("hello"));
}

#[test]
fn future_harness_chat_rows_stay_visible_without_their_config() {
    let mut ws = RegistryDoc::new("dev-a");
    ws.upsert_chat(&chat("chat-1", "dev-a")).unwrap();
    let fields: std::collections::BTreeMap<String, serde_json::Value> = [
        ("id".to_owned(), json!("chat-2")),
        ("deviceId".to_owned(), json!("dev-b")),
        ("createdAt".to_owned(), json!(1_000)),
        (
            "config".to_owned(),
            json!({
                "harness": "harness-from-the-future",
                "model": "novel/model",
                "sandbox": "workspace-write",
            }),
        ),
    ]
    .into_iter()
    .collect();
    ws.put(RegistryRow {
        kind: "chats".into(),
        id: "chat-2".into(),
        seq: 7,
        deleted: false,
        del_hlc: None,
        fields,
        clocks: Default::default(),
    });

    let chats = ws.read_chats().unwrap();
    assert_eq!(chats.len(), 2, "the future-harness row must not vanish");
    let newcomer = chats.iter().find(|c| c.id == "chat-2").expect("visible");
    let config = newcomer
        .config
        .as_ref()
        .expect("an unknown provider keeps the rest of the config");
    assert_eq!(config.harness.as_str(), "harness-from-the-future");
    assert!(!config.harness.is_recognized());
    assert_eq!(config.model.as_deref(), Some("novel/model"));
    assert!(chats.iter().any(|c| c.id == "chat-1" && c.config.is_some()));
}

#[test]
fn field_mutators_round_trip() {
    let mut ws = RegistryDoc::new("dev-a");
    ws.upsert_device(&device("dev-a", "laptop")).unwrap();
    ws.upsert_chat(&chat("chat-1", "dev-a")).unwrap();

    assert!(ws.rename_chat("chat-1", "Renamed").unwrap());
    assert!(ws.set_chat_archived("chat-1", true).unwrap());
    assert!(
        ws.set_chat_last_message("chat-1", "preview text", ts(5_000))
            .unwrap()
    );
    assert!(ws.rename_device("dev-a", "workstation").unwrap());
    assert!(ws.set_device_last_seen("dev-a", ts(6_000)).unwrap());
    assert!(!ws.rename_chat("nope", "x").unwrap());
    assert!(!ws.set_chat_archived("nope", true).unwrap());
    assert!(!ws.rename_device("nope", "x").unwrap());

    let chat = ws.chat("chat-1").unwrap().unwrap();
    assert_eq!(chat.title.as_deref(), Some("Renamed"));
    assert!(chat.archived);
    assert_eq!(chat.last_message_preview.as_deref(), Some("preview text"));
    assert_eq!(chat.last_message_at, Some(ts(5_000)));
    let dev = &ws.read_devices().unwrap()[0];
    assert_eq!(dev.cursor_sdk_version.as_deref(), Some("1.0.31"));
    assert_eq!(dev.name, "workstation");
    assert_eq!(dev.last_seen_at, Some(ts(6_000)));
}

#[test]
fn repeated_host_stamps_write_only_what_changed() {
    let mut ws = RegistryDoc::new("dev-a");
    ws.upsert_chat(&chat("chat-1", "dev-a")).unwrap();
    let mut before = ws.row(KIND_CHATS, "chat-1").unwrap().clocks.clone();
    let mut written = |ws: &mut RegistryDoc| -> Vec<String> {
        let now = ws.row(KIND_CHATS, "chat-1").unwrap().clocks.clone();
        let new = (now.iter()).filter(|(field, at)| before.get(*field) != Some(at)).map(|(field, _)| field.clone());
        let new = new.collect();
        before = now;
        new
    };
    let context = |branch: &str, at: i64| zeron_proto::ConversationSourceContext {
        checkout_id: "co-1".into(),
        repo_root: "/repo".into(),
        cwd: "/repo".into(),
        branch: branch.into(),
        head_sha: None,
        observed_at: ts(at),
    };

    assert!(ws.set_chat_harness_session("chat-1", "hs-1", "/repo", Some("claude")).unwrap());
    assert!(!written(&mut ws).is_empty());
    assert!(ws.set_chat_harness_session("chat-1", "hs-1", "/repo", Some("claude")).unwrap());
    assert!(written(&mut ws).is_empty(), "the same session again");
    ws.set_chat_harness_session("chat-1", "hs-2", "/repo", Some("claude")).unwrap();
    assert_eq!(written(&mut ws), vec!["harnessSessionId".to_string()]);

    ws.set_chat_source_context("chat-1", &context("main", 1_000)).unwrap();
    assert!(!written(&mut ws).is_empty());
    ws.set_chat_source_context("chat-1", &context("main", 9_000)).unwrap();
    assert!(written(&mut ws).is_empty(), "only the observation time moved");
    ws.set_chat_source_context("chat-1", &context("feature", 9_000)).unwrap();
    assert_eq!(written(&mut ws), vec!["branch".to_string(), "sourceContext".to_string()]);

    ws.set_chat_branch("chat-1", "feature").unwrap();
    ws.set_chat_checkout("chat-1", "co-1").unwrap();
    ws.set_chat_room_gen("chat-1", 2).unwrap();
    assert_eq!(written(&mut ws), vec!["roomGen".to_string()]);
    ws.set_chat_room_gen("chat-1", 2).unwrap();
    ws.set_chat_cwd("chat-1", "/tmp").unwrap();
    assert_eq!(written(&mut ws), vec!["cwd".to_string()]);

    ws.set_chat_harness_session("chat-1", "hs-2", "/repo", None).unwrap();
    assert_eq!(written(&mut ws), vec!["harnessSessionHarness".to_string()]);
    ws.set_chat_harness_session("chat-1", "hs-2", "/repo", None).unwrap();
    assert!(written(&mut ws).is_empty());
    let row = ws.chat("chat-1").unwrap().unwrap();
    assert_eq!(row.harness_session_id.as_deref(), Some("hs-2"));
    assert_eq!(row.branch.as_deref(), Some("feature"));
}

#[test]
fn delete_chat_tombstones_row_and_session() {
    let mut ws = RegistryDoc::new("dev-a");
    ws.upsert_chat(&chat("chat-1", "dev-a")).unwrap();
    ws.upsert_session(&session("chat-1", "dev-a", SessionStatus::Idle))
        .unwrap();
    assert!(ws.delete_chat("chat-1").unwrap());
    assert!(ws.read_chats().unwrap().is_empty());
    assert!(ws.read_sessions().unwrap().is_empty());
    assert!(!ws.delete_chat("chat-1").unwrap());
}

#[test]
fn a_space_icon_is_set_whole_survives_upserts_and_clears() {
    use zeron_proto::SpaceIcon;
    let mut ws = RegistryDoc::new("dev-a");
    ws.upsert_space(&space("sp-1", "dev-a", "/home/u/project")).unwrap();
    assert_eq!(ws.space("sp-1").unwrap().unwrap().icon, None);

    let emoji = SpaceIcon { emoji: Some("🚀".into()), image: None, hue: Some("violet".into()) };
    assert!(ws.set_space_icon("sp-1", Some(&emoji)).unwrap());
    assert_eq!(ws.space("sp-1").unwrap().unwrap().icon, Some(emoji));

    let image = SpaceIcon { emoji: None, image: Some("https://edge.test/auth/avatars/ab".into()), hue: None };
    assert!(ws.set_space_icon("sp-1", Some(&image)).unwrap());
    assert_eq!(ws.space("sp-1").unwrap().unwrap().icon, Some(image.clone()));

    ws.upsert_space(&space("sp-1", "dev-a", "/home/u/project")).unwrap();
    assert_eq!(ws.space("sp-1").unwrap().unwrap().icon, Some(image));

    assert!(ws.set_space_icon("sp-1", None).unwrap());
    assert_eq!(ws.space("sp-1").unwrap().unwrap().icon, None);
    assert!(!ws.set_space_icon("nope", None).unwrap());
}

#[test]
fn a_malformed_space_icon_is_no_icon_not_a_lost_row() {
    let mut ws = RegistryDoc::new("dev-a");
    ws.upsert_space(&space("sp-1", "dev-a", "/home/u/project")).unwrap();
    ws.write(KIND_SPACES, "sp-1", OpKind::Update, fields([("icon", json!("🚀"))]));
    let row = ws.space("sp-1").unwrap().expect("the row stays");
    assert_eq!(row.icon, None);
    ws.write(KIND_SPACES, "sp-1", OpKind::Update, fields([("icon", json!({ "image": "file:///etc/passwd" }))]));
    assert_eq!(ws.space("sp-1").unwrap().unwrap().icon, None);
}

#[test]
fn a_projects_level_is_its_own_copys_and_an_unknown_one_asks() {
    use zeron_proto::AccessMode;
    let mut ws = RegistryDoc::new("dev-a");
    for id in ["sp-1", "sp-2"] {
        let mut copy = space(id, "dev-a", &format!("/home/u/{id}"));
        copy.repository_id = Some("commit:abc".into());
        ws.upsert_space(&copy).unwrap();
    }
    let level = |ws: &RegistryDoc, id: &str| ws.space(id).unwrap().expect("the row stays").access;
    assert_eq!(level(&ws, "sp-1"), None);
    assert!(ws.set_space_access("sp-1", Some(AccessMode::Supervised)).unwrap());
    assert_eq!(level(&ws, "sp-1"), Some(AccessMode::Supervised));
    assert_eq!(level(&ws, "sp-2"), None, "another copy of the repository keeps its own");
    ws.upsert_space(&space("sp-1", "dev-a", "/home/u/sp-1")).unwrap();
    assert_eq!(level(&ws, "sp-1"), Some(AccessMode::Supervised), "a rescan keeps it");
    ws.write(KIND_SPACES, "sp-1", OpKind::Update, fields([("access", json!("from-the-future"))]));
    assert_eq!(level(&ws, "sp-1"), Some(AccessMode::Supervised));
    assert!(ws.set_space_access("sp-1", None).unwrap());
    assert_eq!(level(&ws, "sp-1"), None);
    assert!(!ws.set_space_access("nope", None).unwrap());
}

#[test]
fn spaces_round_trip_and_mutate() {
    let mut ws = RegistryDoc::new("dev-a");
    ws.upsert_space(&space("sp-1", "dev-a", "/home/u/project"))
        .unwrap();
    let row = ws.space("sp-1").unwrap().expect("row exists");
    assert_eq!(row.display_name(), "project");
    assert!(!row.git_detected);

    assert!(ws.rename_space("sp-1", Some("My Project")).unwrap());
    assert_eq!(
        ws.space("sp-1").unwrap().unwrap().display_name(),
        "My Project"
    );
    assert!(ws.rename_space("sp-1", None).unwrap());
    assert_eq!(ws.space("sp-1").unwrap().unwrap().display_name(), "project");

    assert!(
        ws.set_space_git(
            "sp-1",
            true,
            Some("checkout-abc"),
            Some("github.com/owner/project"),
            Some("acme/app"),
            ts(4_000),
        )
        .unwrap()
    );
    let row = ws.space("sp-1").unwrap().unwrap();
    assert!(row.git_detected);
    assert_eq!(row.checkout_id.as_deref(), Some("checkout-abc"));
    assert_eq!(
        row.repository_id.as_deref(),
        Some("github.com/owner/project")
    );
    assert_eq!(row.git_checked_at, Some(ts(4_000)));

    assert!(!ws.rename_space("nope", Some("x")).unwrap());
    assert!(
        !ws.set_space_git("nope", true, None, None, None, ts(1))
            .unwrap()
    );
}

#[test]
fn chat_seen_is_monotonic() {
    let mut ws = RegistryDoc::new("dev-a");
    ws.upsert_chat(&chat("chat-1", "dev-a")).unwrap();
    assert!(ws.set_chat_seen("chat-1", ts(5_000)).unwrap());
    assert_eq!(
        ws.chat("chat-1").unwrap().unwrap().last_seen_at,
        Some(ts(5_000))
    );
    let before = ws.generation();
    assert!(ws.set_chat_seen("chat-1", ts(4_000)).unwrap());
    assert_eq!(ws.generation(), before);
    assert_eq!(
        ws.chat("chat-1").unwrap().unwrap().last_seen_at,
        Some(ts(5_000))
    );
    assert!(!ws.set_chat_seen("nope", ts(1)).unwrap());
}

#[test]
fn two_docs_converge_through_a_server() {
    let mut a = RegistryDoc::new("dev-a");
    let mut b = RegistryDoc::new("dev-b");
    a.upsert_device(&device("dev-a", "laptop")).unwrap();
    a.upsert_chat(&chat("chat-a", "dev-a")).unwrap();
    a.upsert_session(&session("chat-a", "dev-a", SessionStatus::Working))
        .unwrap();
    b.upsert_device(&device("dev-b", "vps")).unwrap();
    b.upsert_chat(&chat("chat-b", "dev-b")).unwrap();

    meet(&mut [&mut a, &mut b]);

    let sa = a.read_all().unwrap();
    let sb = b.read_all().unwrap();
    assert_eq!(sa, sb);
    assert_eq!(
        sa.devices.iter().map(|d| d.id.as_str()).collect::<Vec<_>>(),
        vec!["dev-a", "dev-b"]
    );
    assert_eq!(
        sa.chats.iter().map(|c| c.id.as_str()).collect::<Vec<_>>(),
        vec!["chat-a", "chat-b"]
    );
    assert_eq!(sa.sessions.len(), 1);

    a.rename_chat("chat-a", "from a").unwrap();
    b.rename_chat("chat-a", "from b").unwrap();
    meet(&mut [&mut a, &mut b]);
    let title_a = a.chat("chat-a").unwrap().unwrap().title;
    let title_b = b.chat("chat-a").unwrap().unwrap().title;
    assert_eq!(title_a, title_b);
    assert!(matches!(
        title_a.as_deref(),
        Some("from a") | Some("from b")
    ));
}

#[test]
fn late_create_chat_config_survives_a_prior_claim() {
    let mut viewer = RegistryDoc::new("dev-viewer");
    let mut host = RegistryDoc::new("dev-a");

    viewer.upsert_chat(&chat("chat-race", "dev-a")).unwrap();
    std::thread::sleep(std::time::Duration::from_millis(2));
    host.claim_chat("chat-race", Some("/tmp/repo"), Some("space-1"), ts(9_000));

    meet(&mut [&mut viewer, &mut host]);

    for doc in [&viewer, &host] {
        let merged = doc.chat("chat-race").unwrap().expect("merged row");
        assert_eq!(merged.device_id, "dev-a");
        assert_eq!(merged.space_id.as_deref(), Some("space-1"));
        assert_eq!(merged.config, chat("chat-race", "dev-a").config);
        assert_eq!(merged.title.as_deref(), Some("First chat"));
    }
}

#[test]
fn delete_space_cascades_and_converges() {
    let mut a = RegistryDoc::new("dev-a");
    a.upsert_space(&space("sp-1", "dev-a", "/tmp/one")).unwrap();
    a.upsert_space(&space("sp-2", "dev-a", "/tmp/two")).unwrap();
    let mut in_space = chat("chat-1", "dev-a");
    in_space.space_id = Some("sp-1".into());
    let mut other = chat("chat-2", "dev-a");
    other.space_id = Some("sp-2".into());
    a.upsert_chat(&in_space).unwrap();
    a.upsert_chat(&other).unwrap();
    a.upsert_session(&session("chat-1", "dev-a", SessionStatus::Working))
        .unwrap();
    let mut b = RegistryDoc::new("dev-b");
    meet(&mut [&mut a, &mut b]);
    assert_eq!(a.read_all().unwrap(), b.read_all().unwrap());

    let deleted = a.delete_space("sp-1").unwrap();
    assert!(deleted.existed);
    assert_eq!(deleted.chat_ids, vec!["chat-1".to_string()]);
    assert_eq!(a.read_spaces().unwrap().len(), 1);
    meet(&mut [&mut a, &mut b]);

    for ws in [&a, &b] {
        let state = ws.read_all().unwrap();
        assert_eq!(
            state
                .spaces
                .iter()
                .map(|s| s.id.as_str())
                .collect::<Vec<_>>(),
            vec!["sp-2"]
        );
        assert_eq!(
            state
                .chats
                .iter()
                .map(|c| c.id.as_str())
                .collect::<Vec<_>>(),
            vec!["chat-2"]
        );
        assert!(state.sessions.is_empty());
    }
    let again = b.delete_space("sp-1").unwrap();
    assert!(!again.existed);
    assert!(again.chat_ids.is_empty());
}

#[test]
fn a_registry_is_read_back_as_it_was_saved() {
    let mut doc = RegistryDoc::new("dev-a");
    doc.upsert_chat(&chat("chat-1", "dev-a")).unwrap();
    doc.rename_chat("chat-1", "renamed").unwrap();
    let restored = RegistryDoc::from_bytes(&doc.to_bytes().unwrap(), "dev-a").unwrap();
    assert_eq!(restored.read_all().unwrap(), doc.read_all().unwrap());
}

#[test]
fn writes_an_older_version_kept_apart_are_taken_in_once() {
    let mut doc = RegistryDoc::new("dev-a");
    doc.upsert_chat(&chat("chat-1", "dev-a")).unwrap();
    let mut saved: Value = serde_json::from_slice(&doc.to_bytes().unwrap()).unwrap();
    // It kept its own marks beside the writes.
    let batch = |op: Value| json!({ "batch": "b-1", "held": true, "ops": [op] });
    let later = doc.next_hlc();
    saved["pending"] = json!([
        batch(json!({ "kind": "chats", "id": "chat-1", "op": "update", "set": { "title": "offline edit" }, "hlc": later })),
        batch(json!({ "kind": "chats", "id": "chat-1", "op": "update", "set": { "title": "too old" }, "hlc": "0000000000001-000000-dev-a" })),
    ]);
    for field in ["localWrites", "resyncEpoch"] {
        saved.as_object_mut().unwrap().remove(field);
    }
    let read = RegistryDoc::from_bytes(&serde_json::to_vec(&saved).unwrap(), "dev-a").unwrap();
    let title = |d: &RegistryDoc| d.chat("chat-1").unwrap().unwrap().title;
    assert_eq!(title(&read).as_deref(), Some("offline edit"));
    let again: Value = serde_json::from_slice(&read.to_bytes().unwrap()).unwrap();
    assert_eq!(again["pending"], json!([]));
    // An older version refuses a file without them.
    assert_eq!((&again["serverSeq"], &again["gcFloor"]), (&json!(0), &json!(0)));
}

fn pin_sessions(doc: &mut RegistryDoc, ids: &[&str]) {
    for id in ids {
        if doc.chat(id).unwrap().is_none() {
            doc.upsert_chat(&chat(id, "desktop")).unwrap();
        }
        doc.change_sidebar_pin(&zeron_proto::SidebarPinChange::Pin {
            session_id: (*id).into(),
            after: None,
            before: None,
        })
        .unwrap();
    }
}

#[test]
fn sidebar_preferences_preserve_unknown_empty_and_ordered_states() {
    let mut doc = RegistryDoc::new("dev-a");
    assert_eq!(doc.sidebar_preferences(), None);
    assert!(!doc.reconcile_sidebar_pins(false).unwrap());
    assert!(doc.reconcile_sidebar_pins(true).unwrap());
    assert!(
        doc.sidebar_preferences()
            .unwrap()
            .pinned_session_ids
            .is_empty()
    );
    pin_sessions(&mut doc, &["chat-b", "chat-a"]);
    assert_eq!(
        doc.sidebar_preferences().unwrap().pinned_session_ids,
        ["chat-b", "chat-a"]
    );
}

#[test]
fn sidebar_cleanup_waits_for_authority_and_keeps_archived_pins() {
    let mut doc = RegistryDoc::new("desktop");
    pin_sessions(&mut doc, &["live", "archived", "deleted"]);
    let mut archived = chat("archived", "desktop");
    archived.archived = true;
    doc.upsert_chat(&archived).unwrap();
    doc.delete_chat("deleted").unwrap();
    assert!(!doc.reconcile_sidebar_pins(false).unwrap());
    assert_eq!(
        doc.sidebar_preferences().unwrap().pinned_session_ids.len(),
        3
    );
    assert!(doc.reconcile_sidebar_pins(true).unwrap());
    assert_eq!(
        doc.sidebar_preferences().unwrap().pinned_session_ids,
        ["live", "archived"]
    );
    assert!(!doc.reconcile_sidebar_pins(true).unwrap());
}

#[test]
fn sidebar_ignores_old_whole_list_preferences() {
    let mut doc = RegistryDoc::new("desktop");
    doc.upsert_chat(&chat("old", "desktop")).unwrap();
    doc.write(
        KIND_PREFERENCES,
        "sidebar-v1",
        OpKind::Upsert,
        fields([("pinnedSessionIds", json!(["old"]))]),
    );
    assert!(doc.sidebar_preferences().is_none());
    doc.reconcile_sidebar_pins(true).unwrap();
    assert!(
        doc.sidebar_preferences()
            .unwrap()
            .pinned_session_ids
            .is_empty()
    );
    pin_sessions(&mut doc, &["new"]);
    assert_eq!(
        doc.sidebar_preferences().unwrap().pinned_session_ids,
        ["new"]
    );
}

#[test]
fn sidebar_rejects_invalid_or_missing_sessions_before_writing() {
    use zeron_proto::SidebarPinChange;
    let mut doc = RegistryDoc::new("dev-a");
    for id in ["", "invalid id", "missing"] {
        assert!(
            doc.change_sidebar_pin(&SidebarPinChange::Pin {
                session_id: id.into(),
                after: None,
                before: None
            })
            .is_err()
        );
        assert!(doc.sidebar_preferences().is_none());
    }
}

#[test]
fn sidebar_concurrent_additions_keep_overflow_and_allow_removal_and_moves() {
    use zeron_proto::SidebarPinChange;
    let mut a = RegistryDoc::new("a");
    let mut b = RegistryDoc::new("b");
    let ids: Vec<_> = (0..199).map(|i| format!("pin-{i}")).collect();
    for id in ids
        .iter()
        .map(String::as_str)
        .chain(["extra-a", "extra-b", "extra-c"])
    {
        a.upsert_chat(&chat(id, "a")).unwrap();
    }
    pin_sessions(&mut a, &ids.iter().map(String::as_str).collect::<Vec<_>>());
    meet(&mut [&mut a, &mut b]);
    for (doc, id) in [(&mut a, "extra-a"), (&mut b, "extra-b")] {
        doc.change_sidebar_pin(&SidebarPinChange::Pin {
            session_id: id.into(),
            after: None,
            before: None,
        })
        .unwrap();
    }
    meet(&mut [&mut a, &mut b]);
    assert_eq!(
        a.sidebar_preferences().unwrap().pinned_session_ids.len(),
        201
    );
    assert!(!a.reconcile_sidebar_pins(true).unwrap());
    assert!(
        a.change_sidebar_pin(&SidebarPinChange::Pin {
            session_id: "extra-c".into(),
            after: None,
            before: None
        })
        .is_err()
    );
    a.change_sidebar_pin(&SidebarPinChange::Move {
        session_id: "extra-a".into(),
        after: None,
        before: Some("pin-0".into()),
    })
    .unwrap();
    a.change_sidebar_pin(&SidebarPinChange::Unpin {
        session_id: "extra-b".into(),
    })
    .unwrap();
    meet(&mut [&mut a, &mut b]);
    assert_eq!(
        a.sidebar_preferences().unwrap().pinned_session_ids.len(),
        200
    );
    assert_eq!(a.sidebar_preferences(), b.sidebar_preferences());
}

#[test]
fn sidebar_keys_and_membership_survive_restart() {
    use zeron_proto::SidebarPinChange;
    let mut a = RegistryDoc::new("a");
    a.upsert_chat(&chat("pin", "a")).unwrap();
    a.change_sidebar_pin(&SidebarPinChange::Pin {
        session_id: "pin".into(),
        after: None,
        before: None,
    })
    .unwrap();
    let reopened = RegistryDoc::from_bytes(&a.to_bytes().unwrap(), "a").unwrap();
    assert_eq!(a.sidebar_preferences(), reopened.sidebar_preferences());
    assert_eq!(a.ordered_sidebar_pins(), reopened.ordered_sidebar_pins());
}

#[test]
fn sidebar_local_edits_follow_an_observed_future_clock() {
    use zeron_proto::SidebarPinChange;
    let mut doc = RegistryDoc::new("local");
    pin_sessions(&mut doc, &["pin"]);
    let remote = RowOp {
        kind: KIND_SIDEBAR_PINS.into(),
        id: "pin".into(),
        op: OpKind::Upsert,
        set: Some(fields([("pinned", json!(true)), ("orderKey", json!("8"))])),
        hlc: "9999999999999-000001-remote".into(),
        clocks: None,
    };
    let mut row = apply_op(None, &remote).0.unwrap();
    row.seq = 1;
    doc.put(row);
    doc.change_sidebar_pin(&SidebarPinChange::Unpin {
        session_id: "pin".into(),
    })
    .unwrap();
    assert!(
        doc.sidebar_preferences()
            .unwrap()
            .pinned_session_ids
            .is_empty()
    );
    doc.change_sidebar_pin(&SidebarPinChange::Pin {
        session_id: "pin".into(),
        after: None,
        before: None,
    })
    .unwrap();
    assert_eq!(
        doc.sidebar_preferences().unwrap().pinned_session_ids,
        ["pin"]
    );
    assert!(doc.row(KIND_SIDEBAR_PINS, "pin").unwrap().max_clock() > Some(remote.hlc.as_str()));
}

#[test]
fn migration_seeds_upserts_that_lose_to_live_writes() {
    let legacy = crate::workspace::WorkspaceDoc::new();
    legacy.upsert_device(&device("dev-a", "laptop")).unwrap();
    legacy
        .upsert_space(&space("sp-1", "dev-a", "/tmp/one"))
        .unwrap();
    let mut legacy_chat = chat("chat-1", "dev-a");
    legacy_chat.space_id = Some("sp-1".into());
    legacy_chat.title = Some("migrated title".into());
    legacy_chat.last_message_at = Some(ts(400_000));
    legacy.upsert_chat(&legacy_chat).unwrap();
    legacy
        .upsert_session(&session("chat-1", "dev-a", SessionStatus::Idle))
        .unwrap();

    let mut doc = RegistryDoc::new("dev-a");
    let seeded = doc
        .seed_from_workspace(&legacy.read_all().unwrap())
        .unwrap();
    assert_eq!(seeded, 4);
    let state = doc.read_all().unwrap();
    assert_eq!(state, legacy.read_all().unwrap());

    let mut other = RegistryDoc::new("dev-b");
    other
        .seed_from_workspace(&legacy.read_all().unwrap())
        .unwrap();
    meet(&mut [&mut doc, &mut other]);
    assert_eq!(doc.read_all().unwrap(), other.read_all().unwrap());
    assert_eq!(doc.read_all().unwrap(), legacy.read_all().unwrap());

    other.rename_chat("chat-1", "live rename").unwrap();
    meet(&mut [&mut doc, &mut other]);
    assert_eq!(
        doc.chat("chat-1").unwrap().unwrap().title.as_deref(),
        Some("live rename")
    );
}

#[test]
fn completion_marker_replicates_and_survives_next_turn() {
    let mut source = RegistryDoc::new("dev-a");
    let mut viewer = RegistryDoc::new("dev-b");
    let mut row = session("chat-1", "dev-a", SessionStatus::Idle);
    row.last_completed_turn = Some("turn-one".into());
    source.upsert_session(&row).unwrap();
    meet(&mut [&mut source, &mut viewer]);
    assert_eq!(viewer.read_sessions().unwrap(), vec![row.clone()]);
    row.status = SessionStatus::Working;
    source.upsert_session(&row).unwrap();
    meet(&mut [&mut source, &mut viewer]);
    assert_eq!(viewer.read_sessions().unwrap(), vec![row]);
}

fn section_change(doc: &mut RegistryDoc, change: zeron_proto::SidebarSectionChange) {
    doc.change_sidebar_pin(&zeron_proto::SidebarPinChange::Section { change })
        .unwrap();
}

#[test]
fn sidebar_sections_keep_placed_order_across_devices() {
    use zeron_proto::SidebarSectionChange::*;
    let mut a = RegistryDoc::new("a");
    let mut b = RegistryDoc::new("b");
    for id in ["one", "two", "three", "legacy"] {
        a.upsert_chat(&chat(id, "desktop")).unwrap();
    }
    section_change(
        &mut a,
        Create {
            id: "focus".into(),
            name: "Focus".into(),
        },
    );
    let place = |doc: &mut RegistryDoc, id: &str, after: Option<&str>, before: Option<&str>| {
        section_change(
            doc,
            Assign {
                session_id: id.into(),
                section_id: Some("focus".into()),
                after: after.map(Into::into),
                before: before.map(Into::into),
            },
        )
    };
    let order = |doc: &RegistryDoc| {
        doc.sidebar_preferences().unwrap().sections[0]
            .session_ids
            .clone()
    };
    place(&mut a, "two", None, None);
    place(&mut a, "one", None, None);
    assert_eq!(order(&a), ["two", "one"]);
    a.write_sidebar_location("legacy", "focus");
    assert_eq!(order(&a), ["two", "one", "legacy"]);
    place(&mut a, "three", Some("two"), Some("one"));
    assert_eq!(order(&a), ["two", "three", "one", "legacy"]);
    meet(&mut [&mut a, &mut b]);
    assert_eq!(order(&b), ["two", "three", "one", "legacy"]);
    place(&mut b, "legacy", None, Some("two"));
    meet(&mut [&mut b, &mut a]);
    assert_eq!(order(&a), ["legacy", "two", "three", "one"]);
    assert_eq!(order(&a), order(&b));
    section_change(
        &mut a,
        Create {
            id: "later".into(),
            name: "Later".into(),
        },
    );
    a.write_sidebar_location("one", "later");
    assert_eq!(order(&a), ["legacy", "two", "three"]);
}

#[test]
fn sidebar_sections_reorder_and_converge_across_devices() {
    use zeron_proto::SidebarSectionChange::*;
    let mut a = RegistryDoc::new("a");
    let mut b = RegistryDoc::new("b");
    let create = |doc: &mut RegistryDoc, id: &str| {
        section_change(
            doc,
            Create {
                id: id.into(),
                name: id.into(),
            },
        )
    };
    let moved = |doc: &mut RegistryDoc, id: &str, after: Option<&str>, before: Option<&str>| {
        section_change(
            doc,
            Move {
                id: id.into(),
                after: after.map(Into::into),
                before: before.map(Into::into),
            },
        )
    };
    let order = |doc: &RegistryDoc| {
        doc.sidebar_preferences()
            .unwrap()
            .sections
            .into_iter()
            .map(|s| s.id)
            .collect::<Vec<_>>()
    };
    for id in ["one", "two", "three"] {
        create(&mut a, id);
    }
    assert_eq!(order(&a), ["one", "two", "three"]);
    moved(&mut a, "three", None, Some("one"));
    assert_eq!(order(&a), ["three", "one", "two"]);
    meet(&mut [&mut a, &mut b]);
    assert_eq!(order(&b), ["three", "one", "two"]);
    create(&mut b, "four");
    assert_eq!(order(&b), ["three", "one", "two", "four"]);
    moved(&mut a, "one", Some("two"), None);
    moved(&mut b, "four", None, Some("three"));
    meet(&mut [&mut a, &mut b]);
    assert_eq!(order(&a), order(&b));
    assert_eq!(order(&a), ["four", "three", "two", "one"]);
    moved(&mut a, "two", None, Some("four"));
    std::thread::sleep(std::time::Duration::from_millis(5));
    moved(&mut b, "two", Some("one"), None);
    meet(&mut [&mut a, &mut b]);
    assert_eq!(order(&a), order(&b));
    assert_eq!(order(&a), ["four", "three", "one", "two"]);
    section_change(&mut a, Delete { id: "three".into() });
    moved(&mut a, "three", None, Some("four"));
    moved(&mut a, "one", Some("three"), None);
    assert_eq!(order(&a), ["four", "two", "one"]);
    meet(&mut [&mut a, &mut b]);
    moved(&mut a, "one", None, Some("four"));
    std::thread::sleep(std::time::Duration::from_millis(5));
    create(&mut b, "five");
    moved(&mut b, "two", Some("five"), None);
    meet(&mut [&mut a, &mut b]);
    meet(&mut [&mut a, &mut b]);
    assert_eq!(order(&a), order(&b));
    assert_eq!(order(&a), ["one", "four", "five", "two"]);
}

#[test]
fn sidebar_sections_sync_metadata_membership_and_delete_without_deleting_sessions() {
    use zeron_proto::SidebarSectionChange::*;
    let mut a = RegistryDoc::new("a");
    let mut b = RegistryDoc::new("b");
    pin_sessions(&mut a, &["session"]);
    section_change(
        &mut a,
        Create {
            id: "focus".into(),
            name: "Focus".into(),
        },
    );
    section_change(
        &mut a,
        Assign {
            session_id: "session".into(),
            section_id: Some("focus".into()),
            after: None,
            before: None,
        },
    );
    meet(&mut [&mut a, &mut b]);
    let prefs = b.sidebar_preferences().unwrap();
    assert!(prefs.pinned_session_ids.is_empty());
    assert_eq!(prefs.sections[0].session_ids, ["session"]);
    section_change(
        &mut b,
        Rename {
            id: "focus".into(),
            name: "Today".into(),
        },
    );
    section_change(
        &mut a,
        Collapse {
            id: "focus".into(),
            collapsed: true,
        },
    );
    meet(&mut [&mut b, &mut a]);
    let prefs = a.sidebar_preferences().unwrap();
    assert_eq!(prefs, b.sidebar_preferences().unwrap());
    assert_eq!(prefs.sections[0].name, "Today");
    assert!(prefs.sections[0].collapsed);
    let mut archived = a.chat("session").unwrap().unwrap();
    archived.archived = true;
    a.upsert_chat(&archived).unwrap();
    meet(&mut [&mut a, &mut b]);
    assert_eq!(
        b.sidebar_preferences().unwrap().sections[0].session_ids,
        ["session"]
    );
    section_change(&mut b, Delete { id: "focus".into() });
    meet(&mut [&mut a, &mut b]);
    assert!(a.sidebar_preferences().unwrap().sections.is_empty());
    assert!(a.chat("session").unwrap().is_some());
}

#[test]
fn sidebar_sections_concurrent_pin_and_section_moves_converge() {
    use zeron_proto::{SidebarPinChange, SidebarSectionChange::*};
    for reverse in [false, true] {
        let mut a = RegistryDoc::new("a");
        let mut b = RegistryDoc::new("b");
        pin_sessions(&mut a, &["session"]);
        for id in ["focus", "later"] {
            section_change(
                &mut a,
                Create {
                    id: id.into(),
                    name: id.into(),
                },
            );
        }
        meet(&mut [&mut a, &mut b]);
        section_change(
            &mut a,
            Assign {
                session_id: "session".into(),
                section_id: Some("focus".into()),
                after: None,
                before: None,
            },
        );
        section_change(
            &mut b,
            Assign {
                session_id: "session".into(),
                section_id: Some("later".into()),
                after: None,
                before: None,
            },
        );
        if reverse {
            meet(&mut [&mut b, &mut a]);
        } else {
            meet(&mut [&mut a, &mut b]);
        }
        let prefs = a.sidebar_preferences().unwrap();
        assert_eq!(prefs, b.sidebar_preferences().unwrap());
        assert_eq!(
            prefs
                .sections
                .iter()
                .map(|s| s.session_ids.len())
                .sum::<usize>(),
            1
        );
        a.change_sidebar_pin(&SidebarPinChange::Pin {
            session_id: "session".into(),
            after: None,
            before: None,
        })
        .unwrap();
        section_change(
            &mut b,
            Assign {
                session_id: "session".into(),
                section_id: Some("focus".into()),
                after: None,
                before: None,
            },
        );
        if reverse {
            meet(&mut [&mut b, &mut a]);
        } else {
            meet(&mut [&mut a, &mut b]);
        }
        let prefs = a.sidebar_preferences().unwrap();
        assert_eq!(prefs, b.sidebar_preferences().unwrap());
        assert_eq!(
            prefs.pinned_session_ids.len()
                + prefs
                    .sections
                    .iter()
                    .map(|s| s.session_ids.len())
                    .sum::<usize>(),
            1
        );
    }
}

#[test]
fn sidebar_sections_migration_is_replay_safe_and_preserves_newer_remote_intent() {
    use zeron_proto::SidebarSectionChange::*;
    let mut a = RegistryDoc::new("a");
    let mut b = RegistryDoc::new("b");
    a.upsert_chat(&chat("session", "a")).unwrap();
    let import = Import {
        sections: vec![zeron_proto::SidebarSection {
            id: "focus".into(),
            name: "Focus".into(),
            collapsed: true,
            session_ids: vec!["session".into()],
        }],
    };
    section_change(&mut a, import.clone());
    let mut a = RegistryDoc::from_bytes(&a.to_bytes().unwrap(), "a").unwrap();
    meet(&mut [&mut a, &mut b]);
    assert!(b.sidebar_preferences().unwrap().sections[0].collapsed);
    section_change(
        &mut b,
        Assign {
            session_id: "session".into(),
            section_id: None,
            after: None,
            before: None,
        },
    );
    section_change(
        &mut b,
        Rename {
            id: "focus".into(),
            name: "Renamed".into(),
        },
    );
    meet(&mut [&mut a, &mut b]);
    section_change(&mut a, import.clone());
    assert_eq!(a.sidebar_preferences().unwrap().sections[0].name, "Renamed");
    assert!(
        a.sidebar_preferences().unwrap().sections[0]
            .session_ids
            .is_empty()
    );
    section_change(&mut b, Delete { id: "focus".into() });
    meet(&mut [&mut a, &mut b]);
    section_change(&mut a, import);
    assert!(a.sidebar_preferences().unwrap().sections.is_empty());
    assert!(a.chat("session").unwrap().is_some());
}

#[test]
fn sidebar_sections_honor_pin_toggles_from_older_clients() {
    use zeron_proto::SidebarSectionChange::*;
    let mut doc = RegistryDoc::new("a");
    pin_sessions(&mut doc, &["session"]);
    section_change(
        &mut doc,
        Create {
            id: "focus".into(),
            name: "Focus".into(),
        },
    );
    section_change(
        &mut doc,
        Assign {
            session_id: "session".into(),
            section_id: Some("focus".into()),
            after: None,
            before: None,
        },
    );
    assert!(
        doc.sidebar_preferences()
            .unwrap()
            .pinned_session_ids
            .is_empty()
    );
    doc.write(
        KIND_SIDEBAR_PINS,
        "session",
        OpKind::Upsert,
        fields([("pinned", json!(true))]),
    );
    let prefs = doc.sidebar_preferences().unwrap();
    assert_eq!(prefs.pinned_session_ids, ["session"]);
    assert!(prefs.sections[0].session_ids.is_empty());
    doc.write(
        KIND_SIDEBAR_PINS,
        "session",
        OpKind::Upsert,
        fields([("pinned", json!(false))]),
    );
    let prefs = doc.sidebar_preferences().unwrap();
    assert!(prefs.pinned_session_ids.is_empty());
    assert!(prefs.sections[0].session_ids.is_empty());
    section_change(
        &mut doc,
        Assign {
            session_id: "session".into(),
            section_id: Some("focus".into()),
            after: None,
            before: None,
        },
    );
    assert_eq!(
        doc.sidebar_preferences().unwrap().sections[0].session_ids,
        ["session"]
    );
}

#[test]
fn side_chat_origin_syncs_and_survives_updates_and_restart() {
    let mut a = RegistryDoc::new("dev-a");
    let mut b = RegistryDoc::new("dev-b");
    let mut side = chat("side", "dev-a");
    side.parent_chat_id = Some("main".into());
    side.room_gen = Some(2);
    a.upsert_chat(&side).unwrap();
    meet(&mut [&mut a, &mut b]);
    assert_eq!(b.chat("side").unwrap(), Some(side.clone()));
    b.rename_chat("side", "Investigate caching").unwrap();
    meet(&mut [&mut a, &mut b]);
    assert_eq!(
        a.chat("side").unwrap().unwrap().parent_chat_id.as_deref(),
        Some("main")
    );
    let persisted = a.to_bytes().unwrap();
    let restored = RegistryDoc::from_bytes(&persisted, "dev-a").unwrap();
    assert_eq!(
        restored
            .chat("side")
            .unwrap()
            .unwrap()
            .parent_chat_id
            .as_deref(),
        Some("main")
    );
}

#[test]
fn a_child_kind_syncs_and_survives_updates_and_restart() {
    let mut a = RegistryDoc::new("dev-a");
    let mut b = RegistryDoc::new("dev-b");
    let mut sub = chat("sub", "dev-a");
    sub.parent_chat_id = Some("main".into());
    sub.child_kind = Some(zeron_proto::ChildKind::Subagent);
    a.upsert_chat(&sub).unwrap();
    let mut side = chat("side", "dev-a");
    side.parent_chat_id = Some("main".into());
    a.upsert_chat(&side).unwrap();
    meet(&mut [&mut a, &mut b]);
    assert_eq!(b.chat("sub").unwrap(), Some(sub.clone()));
    assert_eq!(b.chat("side").unwrap().unwrap().child_kind, None);
    b.rename_chat("sub", "Survey the tests").unwrap();
    meet(&mut [&mut a, &mut b]);
    assert_eq!(
        a.chat("sub").unwrap().unwrap().child_kind,
        Some(zeron_proto::ChildKind::Subagent)
    );
    let restored = RegistryDoc::from_bytes(&a.to_bytes().unwrap(), "dev-a").unwrap();
    assert_eq!(
        restored.chat("sub").unwrap().unwrap().child_kind,
        Some(zeron_proto::ChildKind::Subagent)
    );
}

#[test]
fn a_deleted_device_row_reads_as_deleted_not_unknown() {
    let mut ws = RegistryDoc::new("dev-a");
    ws.upsert_device(&device("laptop", "Laptop")).unwrap();
    assert!(!ws.device_deleted("laptop"));
    assert!(!ws.device_deleted("never-heard-of"));
    ws.put(RegistryRow::tombstone(KIND_DEVICES, "cloud-1", hlc_by(5_000, "elsewhere")));
    assert!(ws.device_deleted("cloud-1"));
    assert!(ws.read_devices().unwrap().iter().all(|d| d.id != "cloud-1"));
    let mut back = device("cloud-1", "Cloud session");
    back.last_seen_at = Some(ts(9_000));
    ws.upsert_device(&back).unwrap();
    assert!(!ws.device_deleted("cloud-1"));
}

#[test]
fn a_device_removed_from_another_is_gone_everywhere_and_comes_back_on_its_own_boot() {
    let mut a = RegistryDoc::new("dev-a");
    a.upsert_device(&device("dev-a", "Laptop")).unwrap();
    let mut b = RegistryDoc::new("dev-b");
    b.upsert_device(&device("dev-b", "Old box")).unwrap();
    let mut box_chat = chat("chat-b", "dev-b");
    box_chat.space_id = Some("sp-b".into());
    b.upsert_chat(&box_chat).unwrap();
    b.upsert_space(&space("sp-b", "dev-b", "/srv/app")).unwrap();
    meet(&mut [&mut a, &mut b]);
    assert_eq!(a.read_devices().unwrap().len(), 2);

    assert!(a.delete_device("dev-b").unwrap());
    assert!(a.read_devices().unwrap().iter().all(|d| d.id != "dev-b"));
    assert!(a.device_deleted("dev-b"));
    meet(&mut [&mut a, &mut b]);
    for ws in [&a, &b] {
        let ids: Vec<String> = ws.read_devices().unwrap().into_iter().map(|d| d.id).collect();
        assert_eq!(ids, vec!["dev-a".to_string()]);
        assert!(ws.device_deleted("dev-b"));
        assert_eq!(ws.read_chats().unwrap().len(), 1);
        assert_eq!(ws.read_spaces().unwrap().len(), 1);
    }
    assert!(!a.delete_device("dev-b").unwrap());
    assert!(!a.delete_device("never-heard-of").unwrap());
    assert!(!a.rename_device("dev-b", "x").unwrap());

    b.upsert_device(&device("dev-b", "Old box")).unwrap();
    meet(&mut [&mut a, &mut b]);
    for ws in [&a, &b] {
        assert!(!ws.device_deleted("dev-b"));
        assert_eq!(ws.read_devices().unwrap().len(), 2);
    }
}

#[test]
fn a_chat_sleeps_wakes_once_and_clears() {
    use zeron_proto::{ChatSleep, SleepState};
    let mut ws = RegistryDoc::new("dev-a");
    ws.upsert_chat(&chat("chat-1", "dev-a")).unwrap();
    assert!(!ws.wake_chat("chat-1", ts(2_000)).unwrap(), "nothing to wake");

    assert!(ws.set_chat_sleep("chat-1", Some(ts(9_000)), ts(1_000)).unwrap());
    let sleep = ws.chat("chat-1").unwrap().unwrap().sleep;
    assert_eq!(sleep, Some(ChatSleep { until: ts(9_000), at: ts(1_000), woke_at: None }));

    assert!(ws.wake_chat("chat-1", ts(3_000)).unwrap());
    assert!(!ws.wake_chat("chat-1", ts(4_000)).unwrap(), "the first wake is the one shown");
    let woke = ws.chat("chat-1").unwrap().unwrap();
    assert_eq!(woke.sleep.as_ref().unwrap().woke_at, Some(ts(3_000)));
    assert_eq!(woke.sleep_state(ts(3_500)), SleepState::Woke { at: ts(3_000) });

    assert!(ws.set_chat_sleep("chat-1", Some(ts(20_000)), ts(5_000)).unwrap());
    assert_eq!(ws.chat("chat-1").unwrap().unwrap().sleep.unwrap().woke_at, None);
    assert!(ws.set_chat_sleep("chat-1", None, ts(6_000)).unwrap());
    assert_eq!(ws.chat("chat-1").unwrap().unwrap().sleep, None);
    assert!(!ws.set_chat_sleep("missing", Some(ts(9_000)), ts(1_000)).unwrap());
}

#[test]
fn a_sleep_set_on_one_device_and_a_wake_on_its_host_both_land() {
    let mut host = RegistryDoc::new("host");
    let mut viewer = RegistryDoc::new("viewer");
    host.upsert_chat(&chat("chat-1", "host")).unwrap();
    meet(&mut [&mut host, &mut viewer]);
    assert!(viewer.set_chat_sleep("chat-1", Some(ts(90_000)), ts(1_000)).unwrap());
    meet(&mut [&mut host, &mut viewer]);
    assert_eq!(host.chat("chat-1").unwrap().unwrap().sleep.unwrap().until, ts(90_000));
    std::thread::sleep(std::time::Duration::from_millis(3));
    assert!(host.wake_chat("chat-1", ts(2_000)).unwrap());
    meet(&mut [&mut host, &mut viewer]);
    let seen = viewer.chat("chat-1").unwrap().unwrap().sleep.unwrap();
    assert_eq!((seen.until, seen.woke_at), (ts(90_000), Some(ts(2_000))));
}

#[test]
fn a_wait_replicates_and_an_unreadable_one_costs_only_the_wait() {
    let mut host = RegistryDoc::new("host");
    let mut viewer = RegistryDoc::new("viewer");
    let mut row = session("chat", "host", SessionStatus::Idle);
    row.waiting = Some(zeron_proto::SessionWaiting {
        since: ts(3_000),
        on: vec![zeron_proto::WaitingOn::runtime("bn1", zeron_proto::WaitingKind::Agent, "Review the diff")],
    });
    host.upsert_session(&row).unwrap();
    meet(&mut [&mut host, &mut viewer]);
    assert_eq!(viewer.read_sessions().unwrap(), vec![row.clone()]);

    host.write(KIND_SESSIONS, "chat", OpKind::Update, fields([("waiting", json!({ "since": "soon" }))]));
    meet(&mut [&mut host, &mut viewer]);
    let read = viewer.read_sessions().unwrap();
    assert_eq!(read.len(), 1);
    assert_eq!(read[0].waiting, None);
}

const REPOSITORY: &str = "commit:root1";

fn add_copy(doc: &mut RegistryDoc, id: &str, path: &str, repository: Option<&str>) {
    let device = doc.device_id().to_owned();
    doc.upsert_space(&space(id, &device, path)).unwrap();
    doc.set_space_git(id, true, None, repository, None, ts(2_000)).unwrap();
}

fn shown_name(doc: &RegistryDoc, id: &str) -> String {
    doc.space(id).unwrap().expect("the row").display_name().to_owned()
}

fn rocket() -> zeron_proto::SpaceIcon {
    zeron_proto::SpaceIcon { emoji: Some("🚀".into()), image: None, hue: Some("violet".into()) }
}

fn shown_emoji(doc: &RegistryDoc, id: &str) -> Option<String> {
    doc.space(id).unwrap().expect("the row").icon.and_then(|icon| icon.emoji)
}

fn existing_copy(
    doc: &mut RegistryDoc,
    id: &str,
    device: &str,
    path: &str,
    created_ms: i64,
    name: Option<(&str, i64)>,
    icon: Option<(&str, i64)>,
) {
    let mut set = fields([
        ("id", json!(id)),
        ("deviceId", json!(device)),
        ("path", json!(path)),
        ("repositoryId", json!(REPOSITORY)),
        ("createdAt", json!(1_500)),
    ]);
    let mut clocks = BTreeMap::new();
    if let Some((name, ms)) = name {
        set.insert("name".into(), json!(name));
        clocks.insert("name".to_owned(), encode_hlc(ms, 0, device));
    }
    if let Some((emoji, ms)) = icon {
        set.insert("icon".into(), json!({ "emoji": emoji }));
        clocks.insert("icon".to_owned(), encode_hlc(ms, 0, device));
    }
    doc.apply_ops(vec![RowOp {
        kind: KIND_SPACES.into(),
        id: id.into(),
        op: OpKind::Upsert,
        set: Some(set),
        hlc: encode_hlc(created_ms, 0, device),
        clocks: Some(clocks),
    }]);
}

#[test]
fn a_rename_on_one_device_shows_on_every_copy_of_the_repository() {
    let mut a = RegistryDoc::new("dev-a");
    let mut b = RegistryDoc::new("dev-b");
    add_copy(&mut a, "sp-a", "/home/a/flint", Some(REPOSITORY));
    add_copy(&mut b, "sp-b", "/Users/b/flint-copy", Some(REPOSITORY));
    meet(&mut [&mut a, &mut b]);
    assert_eq!(shown_name(&a, "sp-b"), "flint-copy", "no choice yet: its own folder");

    assert!(a.rename_space("sp-a", Some("Flint")).unwrap());
    meet(&mut [&mut a, &mut b]);
    for doc in [&a, &b] {
        assert_eq!(shown_name(doc, "sp-a"), "Flint");
        assert_eq!(shown_name(doc, "sp-b"), "Flint");
        assert!(doc.read_spaces().unwrap().iter().all(|s| s.name.as_deref() == Some("Flint")));
    }

    std::thread::sleep(std::time::Duration::from_millis(2));
    assert!(b.rename_space("sp-b", Some("Flint 2")).unwrap());
    meet(&mut [&mut a, &mut b]);
    assert_eq!(shown_name(&a, "sp-a"), "Flint 2");

    std::thread::sleep(std::time::Duration::from_millis(2));
    assert!(a.rename_space("sp-a", None).unwrap());
    meet(&mut [&mut a, &mut b]);
    assert_eq!(shown_name(&b, "sp-a"), "flint");
    assert_eq!(shown_name(&b, "sp-b"), "flint-copy");
}

#[test]
fn an_icon_set_on_one_device_shows_on_every_copy_and_clears_for_all() {
    let mut a = RegistryDoc::new("dev-a");
    let mut b = RegistryDoc::new("dev-b");
    add_copy(&mut a, "sp-a", "/home/a/flint", Some(REPOSITORY));
    add_copy(&mut b, "sp-b", "/Users/b/flint", Some(REPOSITORY));
    meet(&mut [&mut a, &mut b]);

    assert!(b.set_space_icon("sp-b", Some(&rocket())).unwrap());
    meet(&mut [&mut a, &mut b]);
    for doc in [&a, &b] {
        assert_eq!(doc.space("sp-a").unwrap().unwrap().icon, Some(rocket()));
        assert_eq!(doc.space("sp-b").unwrap().unwrap().icon, Some(rocket()));
    }

    std::thread::sleep(std::time::Duration::from_millis(2));
    assert!(a.set_space_icon("sp-a", None).unwrap());
    meet(&mut [&mut a, &mut b]);
    for doc in [&a, &b] {
        assert_eq!(shown_emoji(doc, "sp-a"), None);
        assert_eq!(shown_emoji(doc, "sp-b"), None);
    }
}

#[test]
fn a_device_adding_the_repository_later_inherits_both() {
    let mut a = RegistryDoc::new("dev-a");
    add_copy(&mut a, "sp-a", "/home/a/flint", Some(REPOSITORY));
    meet(&mut [&mut a]);
    a.rename_space("sp-a", Some("Flint")).unwrap();
    a.set_space_icon("sp-a", Some(&rocket())).unwrap();
    meet(&mut [&mut a]);

    std::thread::sleep(std::time::Duration::from_millis(2));
    let mut c = RegistryDoc::new("dev-c");
    meet(&mut [&mut a, &mut c]);
    add_copy(&mut c, "sp-c", "/srv/flint-three", Some(REPOSITORY));
    assert_eq!(shown_name(&c, "sp-c"), "Flint");
    assert_eq!(shown_emoji(&c, "sp-c").as_deref(), Some("🚀"));
    meet(&mut [&mut a, &mut c]);
    assert_eq!(shown_name(&a, "sp-a"), "Flint", "the newcomer changes nobody");
    assert_eq!(shown_name(&a, "sp-c"), "Flint");
    assert_eq!(shown_emoji(&a, "sp-a").as_deref(), Some("🚀"));
}

#[test]
fn a_copy_stamped_after_it_was_named_joins_with_its_choice() {
    let mut doc = RegistryDoc::new("dev-a");
    add_copy(&mut doc, "sp-a", "/a/flint", Some(REPOSITORY));
    doc.upsert_space(&space("sp-b", "dev-a", "/b/flint")).unwrap();
    doc.rename_space("sp-b", Some("Named early")).unwrap();
    assert_eq!(shown_name(&doc, "sp-a"), "flint", "not known as a copy yet");
    doc.set_space_git("sp-b", true, None, Some(REPOSITORY), None, ts(2_000)).unwrap();
    assert_eq!(shown_name(&doc, "sp-a"), "Named early");
}

#[test]
fn copies_that_already_disagree_settle_on_the_most_recently_set() {
    let mut one = RegistryDoc::new("reader-1");
    existing_copy(&mut one, "sp-a", "dev-a", "/a/flint", 1_000_000_000_000, Some(("Older", 1_000_000_000_100)), Some(("🆕", 1_000_000_000_400)));
    existing_copy(&mut one, "sp-b", "dev-b", "/b/flint", 1_000_000_000_000, Some(("Newer", 1_000_000_000_300)), Some(("🐢", 1_000_000_000_200)));
    let mut two = RegistryDoc::new("reader-2");
    existing_copy(&mut two, "sp-b", "dev-b", "/b/flint", 1_000_000_000_000, Some(("Newer", 1_000_000_000_300)), Some(("🐢", 1_000_000_000_200)));
    existing_copy(&mut two, "sp-a", "dev-a", "/a/flint", 1_000_000_000_000, Some(("Older", 1_000_000_000_100)), Some(("🆕", 1_000_000_000_400)));
    for doc in [&one, &two] {
        for id in ["sp-a", "sp-b"] {
            assert_eq!(shown_name(doc, id), "Newer");
            assert_eq!(shown_emoji(doc, id).as_deref(), Some("🆕"));
        }
    }

    assert!(one.rename_space("sp-a", Some("Now")).unwrap());
    assert_eq!(shown_name(&one, "sp-b"), "Now");
}

#[test]
fn a_name_written_only_at_creation_is_no_choice_unless_it_says_something() {
    let mut doc = RegistryDoc::new("reader");
    existing_copy(&mut doc, "sp-a", "dev-a", "/a/flint", 1_000_000_000_000, Some(("Chosen", 1_000_000_000_100)), None);
    let mut folder = space("sp-b", "dev-b", "/b/flint");
    folder.name = Some("flint".into());
    folder.repository_id = Some(REPOSITORY.into());
    doc.upsert_space(&folder).unwrap();
    assert_eq!(shown_name(&doc, "sp-b"), "Chosen");

    let mut doc = RegistryDoc::new("reader");
    let migrated = encode_hlc(1_000_000_000_500, 0, "migration");
    doc.apply_ops(vec![RowOp {
        kind: KIND_SPACES.into(),
        id: "sp-m".into(),
        op: OpKind::Upsert,
        set: Some(fields([
            ("id", json!("sp-m")),
            ("deviceId", json!("dev-m")),
            ("path", json!("/m/flint")),
            ("name", json!("Migrated")),
            ("repositoryId", json!(REPOSITORY)),
            ("createdAt", json!(1_500)),
        ])),
        hlc: migrated,
        clocks: None,
    }]);
    add_copy(&mut doc, "sp-a", "/a/flint", Some(REPOSITORY));
    assert_eq!(shown_name(&doc, "sp-a"), "Migrated");
}

#[test]
fn local_and_folder_projects_keep_their_own_name_and_icon() {
    let local = Some("local:abc");
    let mut a = RegistryDoc::new("dev-a");
    let mut b = RegistryDoc::new("dev-b");
    add_copy(&mut a, "local-a", "/a/scratch", local);
    add_copy(&mut b, "local-b", "/b/scratch", local);
    a.upsert_space(&space("folder-a", "dev-a", "/a/notes")).unwrap();
    b.upsert_space(&space("folder-b", "dev-b", "/b/notes")).unwrap();
    a.rename_space("local-a", Some("Mine")).unwrap();
    a.set_space_icon("local-a", Some(&rocket())).unwrap();
    a.rename_space("folder-a", Some("My notes")).unwrap();
    meet(&mut [&mut a, &mut b]);

    for doc in [&a, &b] {
        assert_eq!(shown_name(doc, "local-a"), "Mine", "shown everywhere, as ever");
        assert_eq!(shown_emoji(doc, "local-a").as_deref(), Some("🚀"));
        assert_eq!(shown_name(doc, "local-b"), "scratch");
        assert_eq!(shown_emoji(doc, "local-b"), None);
        assert_eq!(shown_name(doc, "folder-a"), "My notes");
        assert_eq!(shown_name(doc, "folder-b"), "notes");
    }
}

#[test]
fn an_older_engine_writing_only_its_own_row_still_reaches_every_copy() {
    let mut doc = RegistryDoc::new("dev-a");
    add_copy(&mut doc, "sp-a", "/a/flint", Some(REPOSITORY));
    add_copy(&mut doc, "sp-b", "/b/flint", Some(REPOSITORY));
    assert!(doc.rename_space("sp-a", Some("From a new engine")).unwrap());
    doc.set_space_icon("sp-a", Some(&rocket())).unwrap();

    std::thread::sleep(std::time::Duration::from_millis(2));
    doc.write(KIND_SPACES, "sp-b", OpKind::Update, fields([("name", json!("From an old engine"))]));
    assert_eq!(shown_name(&doc, "sp-a"), "From an old engine");

    std::thread::sleep(std::time::Duration::from_millis(2));
    doc.write(KIND_SPACES, "sp-b", OpKind::Update, fields([("icon", Value::Null)]));
    assert_eq!(shown_emoji(&doc, "sp-a"), None);
}

#[test]
fn an_older_engine_still_reads_the_name_and_icon_on_the_row_they_were_set_on() {
    let mut doc = RegistryDoc::new("dev-a");
    add_copy(&mut doc, "sp-a", "/a/flint", Some(REPOSITORY));
    add_copy(&mut doc, "sp-b", "/b/flint", Some(REPOSITORY));
    let before = doc.row(KIND_SPACES, "sp-b").unwrap().clone();
    doc.rename_space("sp-a", Some("Flint")).unwrap();
    doc.set_space_icon("sp-a", Some(&rocket())).unwrap();

    let own = doc.row(KIND_SPACES, "sp-a").unwrap();
    assert_eq!(own.fields.get("name"), Some(&json!("Flint")));
    assert_eq!(own.fields.get("icon"), Some(&json!(rocket())));
    assert_eq!(*doc.row(KIND_SPACES, "sp-b").unwrap(), before);
}

#[test]
fn a_look_outlives_a_deleted_copy_and_comes_back_with_the_next() {
    let mut doc = RegistryDoc::new("dev-a");
    add_copy(&mut doc, "sp-a", "/a/flint", Some(REPOSITORY));
    doc.rename_space("sp-a", Some("Flint")).unwrap();
    doc.delete_space("sp-a").unwrap();
    assert!(doc.read_spaces().unwrap().is_empty());
    add_copy(&mut doc, "sp-b", "/b/flint", Some(REPOSITORY));
    assert_eq!(shown_name(&doc, "sp-b"), "Flint");
}

#[test]
fn an_unreadable_look_never_loses_a_project_row() {
    let mut doc = RegistryDoc::new("dev-a");
    add_copy(&mut doc, "sp-a", "/a/flint", Some(REPOSITORY));
    doc.rename_space("sp-a", Some("Flint")).unwrap();
    doc.set_space_icon("sp-a", Some(&rocket())).unwrap();
    std::thread::sleep(std::time::Duration::from_millis(2));
    for row in doc.rows("repositoryLooks").cloned().collect::<Vec<_>>() {
        doc.write(&row.kind, &row.id, OpKind::Update, fields([("name", json!(7)), ("icon", json!("🚀"))]));
    }
    assert_eq!(doc.read_spaces().unwrap().len(), 1);
    assert_eq!(shown_name(&doc, "sp-a"), "Flint");
    assert_eq!(shown_emoji(&doc, "sp-a").as_deref(), Some("🚀"));

    doc.write(KIND_SPACES, "sp-a", OpKind::Update, fields([("icon", json!({ "image": "file:///etc/passwd" }))]));
    assert_eq!(doc.read_spaces().unwrap().len(), 1);
    assert_eq!(shown_emoji(&doc, "sp-a"), None);
}

#[test]
fn sidebar_reconcile_with_read_chats_matches_and_leaves_lists_alone() {
    let build = || {
        let mut doc = RegistryDoc::new("desktop");
        pin_sessions(&mut doc, &["live", "archived", "deleted"]);
        let mut archived = chat("archived", "desktop");
        archived.archived = true;
        doc.upsert_chat(&archived).unwrap();
        doc.delete_chat("deleted").unwrap();
        doc
    };
    let mut reference = build();
    let mut publishing = build();
    let before = publishing.read_all().unwrap();
    for authoritative in [false, true, true] {
        let expected = reference.reconcile_sidebar_pins(authoritative).unwrap();
        let state = publishing.read_all().unwrap();
        let got = publishing
            .reconcile_sidebar_pins_with(authoritative, state.chats.iter().map(|c| c.id.as_str()))
            .unwrap();
        assert_eq!(got, expected);
        assert_eq!(publishing.sidebar_preferences(), reference.sidebar_preferences());
    }
    assert_eq!(
        publishing.sidebar_preferences().unwrap().pinned_session_ids,
        ["live", "archived"]
    );
    assert_eq!(publishing.read_all().unwrap(), before);
}

#[test]
fn cached_reads_match_full_reads_under_every_mutation() {
    let mut seed = 0x2545_F491_4F6C_DD1Du64;
    let mut next = |n: u64| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        seed % n
    };
    let statuses = [SessionStatus::Idle, SessionStatus::Working, SessionStatus::AwaitingInput];
    let mut doc = RegistryDoc::new("host");
    let mut other = RegistryDoc::new("peer");
    for step in 0..3_000 {
        let id = format!("c{}", next(24));
        match next(7) {
            0 => doc.upsert_chat(&chat(&id, "host")).unwrap(),
            1 => {
                doc.rename_chat(&id, &format!("title {step}")).unwrap();
            }
            2 => {
                doc.delete_chat(&id).unwrap();
            }
            3 => doc
                .upsert_session(&session(&id, "host", statuses[next(3) as usize]))
                .unwrap(),
            4 | 5 => {
                if next(2) == 0 {
                    other.upsert_chat(&chat(&id, "peer")).unwrap();
                } else {
                    other
                        .upsert_session(&session(&id, "peer", statuses[next(3) as usize]))
                        .unwrap();
                }
                meet(&mut [&mut doc, &mut other]);
            }
            _ => {
                doc.set_chat_archived(&id, next(2) == 0).unwrap();
            }
        }
        if next(3) > 0 {
            doc.read_chats().unwrap();
            doc.read_sessions().unwrap();
            doc.read_devices().unwrap();
        }
    }
    doc.read_chats().unwrap();
    doc.read_sessions().unwrap();
}

#[test]
fn a_session_status_stream_parses_only_the_rows_that_changed() {
    let mut doc = RegistryDoc::new("host");
    for i in 0..300 {
        doc.upsert_chat(&chat(&format!("c{i}"), "host")).unwrap();
        doc.upsert_session(&session(&format!("c{i}"), "host", SessionStatus::Idle)).unwrap();
    }
    doc.read_chats().unwrap();
    doc.read_sessions().unwrap();
    let chats_version = doc.kind_version(KIND_CHATS);
    let statuses = [SessionStatus::Working, SessionStatus::Idle];
    let before = doc.rows_parsed();
    for turn in 0..200 {
        let id = format!("c{}", turn % 5);
        doc.upsert_session(&session(&id, "host", statuses[turn % 2])).unwrap();
        let sessions = doc.read_sessions().unwrap();
        assert_eq!(sessions.len(), 300);
    }
    let parsed = doc.rows_parsed() - before;
    assert!(parsed <= 200, "{parsed} rows parsed for 200 one-row changes");
    assert_eq!(doc.kind_version(KIND_CHATS), chats_version, "a session change counted as a chat change");
}

fn same_replica(a: &RegistryDoc, b: &RegistryDoc) {
    assert_eq!(a.read_chats().unwrap(), b.read_chats().unwrap());
    assert_eq!(a.read_sessions().unwrap(), b.read_sessions().unwrap());
    assert_eq!(a.read_devices().unwrap(), b.read_devices().unwrap());
}

#[test]
fn a_registry_saved_as_deltas_loads_back_the_same() {
    let mut doc = RegistryDoc::new("host");
    let mut peer = RegistryDoc::new("peer");
    for i in 0..50 {
        doc.upsert_chat(&chat(&format!("c{i}"), "host")).unwrap();
    }
    let base = doc.to_bytes().unwrap();
    doc.mark_saved();
    let mut deltas = Vec::new();
    for step in 0..60u64 {
        let id = format!("c{}", step % 7);
        match step % 4 {
            0 => doc.upsert_session(&session(&id, "host", SessionStatus::Working)).unwrap(),
            1 => {
                doc.rename_chat(&id, &format!("t{step}")).unwrap();
            }
            2 => {
                peer.upsert_session(&session(&format!("p{step}"), "peer", SessionStatus::Idle)).unwrap();
                meet(&mut [&mut doc, &mut peer]);
            }
            _ => {
                doc.delete_chat(&id).unwrap();
            }
        }
        deltas.push(doc.delta_bytes().unwrap());
        doc.mark_saved();
    }
    let (loaded, clean) = RegistryDoc::from_saved(&base, &deltas, &[], "host").unwrap();
    assert!(clean);
    same_replica(&doc, &loaded);
}

#[test]
fn a_session_status_change_saves_one_row_not_the_registry() {
    let mut doc = RegistryDoc::new("host");
    for i in 0..300 {
        doc.upsert_chat(&chat(&format!("c{i}"), "host")).unwrap();
        doc.upsert_session(&session(&format!("c{i}"), "host", SessionStatus::Idle)).unwrap();
    }
    let whole = doc.to_bytes().unwrap().len();
    doc.mark_saved();
    let statuses = [SessionStatus::Working, SessionStatus::Idle];
    for turn in 0..100 {
        doc.upsert_session(&session(&format!("c{}", turn % 5), "host", statuses[turn % 2])).unwrap();
        let delta = doc.delta_bytes().unwrap().len();
        assert!(delta < 2_000, "a one-row change saved {delta} B (whole registry {whole} B)");
        doc.mark_saved();
    }
    assert!(whole > 100_000, "fixture too small: {whole} B");
}

#[test]
fn a_broken_delta_chain_keeps_what_came_after() {
    let mut doc = RegistryDoc::new("host");
    let base = doc.to_bytes().unwrap();
    doc.mark_saved();
    doc.upsert_chat(&chat("kept", "host")).unwrap();
    let first = doc.delta_bytes().unwrap();
    doc.mark_saved();
    doc.upsert_chat(&chat("after", "host")).unwrap();
    let after = doc.delta_bytes().unwrap();
    let (loaded, clean) =
        RegistryDoc::from_saved(&base, &[first, b"not json".to_vec(), after], &[], "host").unwrap();
    assert!(!clean);
    let ids: Vec<String> = loaded.read_chats().unwrap().into_iter().map(|c| c.id).collect();
    assert_eq!(ids, ["after", "kept"], "the write after the break was lost");
    let at = |doc: &RegistryDoc| (doc.clock.last_ms, doc.clock.counter);
    assert_eq!(at(&loaded), at(&doc), "the next write would be stamped before the last one");
}

#[test]
fn a_short_waiting_label_syncs_as_is() {
    let mut doc = RegistryDoc::new("dev-a");
    let mut row = session("chat-1", "dev-a", SessionStatus::Idle);
    row.waiting = Some(zeron_proto::SessionWaiting {
        since: ts(3_200),
        on: vec![zeron_proto::WaitingOn {
            id: "agent-1".into(),
            kind: zeron_proto::WaitingKind::Agent,
            label: "Review the diff".into(),
            child_chat_id: Some("child-1".into()),
            device_id: Some("dev-b".into()),
            harness: None,
            started_at: Some(ts(3_100)),
        }],
    });
    doc.upsert_session(&row).unwrap();
    assert_eq!(doc.read_sessions().unwrap(), vec![row]);
}

#[test]
fn a_description_is_kept_when_it_says_something_else() {
    let mut doc = RegistryDoc::new("dev-a");
    let mut row = session("chat-1", "dev-a", SessionStatus::Working);
    row.background_tasks = vec![zeron_proto::BackgroundTask {
        id: "bgsh".into(),
        command: "npm run dev".into(),
        description: Some("Start the dev server".into()),
        started_at: ts(3_100),
    }];
    doc.upsert_session(&row).unwrap();
    assert_eq!(doc.read_sessions().unwrap(), vec![row]);
}

