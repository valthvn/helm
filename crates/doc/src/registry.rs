use std::collections::{BTreeMap, HashMap, HashSet};

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use zeron_proto::{Chat, ChatConfig, Device, MAX_SIDEBAR_PINS, Session, SidebarPreferences, Space};

use crate::schema::DocError;
use crate::workspace::{DeletedSpace, WorkspaceState};

pub const KIND_DEVICES: &str = "devices";
pub const KIND_SPACES: &str = "spaces";
pub const KIND_CHATS: &str = "chats";
pub const KIND_SESSIONS: &str = "sessions";
pub const KIND_PREFERENCES: &str = "preferences";

pub const SIDEBAR_PINS_STATE_ID: &str = "sidebarPins";
pub const KIND_SIDEBAR_PINS: &str = "sidebarPins";
pub const KIND_REPOSITORY_LOOKS: &str = "repositoryLooks";
mod repository_looks;
mod row_cache;
mod sidebar_pins;
mod sidebar_sections;

pub const REGISTRY_DOC_ID: &str = "registry1";

pub fn encode_hlc(ms: i64, counter: u32, device: &str) -> String {
    format!("{ms:013}-{counter:06}-{device}")
}

fn hlc_newer(a: &str, b: Option<&str>) -> bool {
    match b {
        None => true,
        Some(b) => a > b,
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct HlcClock {
    last_ms: i64,
    counter: u32,
}

impl HlcClock {
    fn next(&mut self, now_ms: i64, device: &str) -> String {
        if now_ms > self.last_ms {
            self.last_ms = now_ms;
            self.counter = 0;
        } else {
            self.counter += 1;
            if self.counter > 999_999 {
                self.last_ms += 1;
                self.counter = 0;
            }
        }
        encode_hlc(self.last_ms, self.counter, device)
    }

    /// Stamps what comes next after what `other` stamped.
    fn follow(&mut self, other: &Self) {
        if (other.last_ms, other.counter) > (self.last_ms, self.counter) {
            *self = other.clone();
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RegistryRow {
    pub kind: String,
    pub id: String,
    #[serde(default)]
    pub seq: u64,
    #[serde(default)]
    pub deleted: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub del_hlc: Option<String>,
    #[serde(default)]
    pub fields: BTreeMap<String, Value>,
    #[serde(default)]
    pub clocks: BTreeMap<String, String>,
}

impl RegistryRow {
    fn tombstone(kind: &str, id: &str, hlc: String) -> Self {
        Self {
            kind: kind.to_string(),
            id: id.to_string(),
            seq: 0,
            deleted: true,
            del_hlc: Some(hlc),
            fields: BTreeMap::new(),
            clocks: BTreeMap::new(),
        }
    }

    fn max_clock(&self) -> Option<&str> {
        let mut max = self.del_hlc.as_deref();
        for clock in self.clocks.values() {
            if max.is_none_or(|m| clock.as_str() > m) {
                max = Some(clock);
            }
        }
        max
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum OpKind {
    Upsert,
    Update,
    Delete,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RowOp {
    pub kind: String,
    pub id: String,
    pub op: OpKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub set: Option<BTreeMap<String, Value>>,
    pub hlc: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub clocks: Option<BTreeMap<String, String>>,
}

impl RowOp {
    fn clock_for<'a>(&'a self, field: &str) -> &'a str {
        self.clocks
            .as_ref()
            .and_then(|c| c.get(field))
            .map_or(self.hlc.as_str(), String::as_str)
    }
}

pub fn apply_op(row: Option<&RegistryRow>, op: &RowOp) -> (Option<RegistryRow>, bool) {
    if op.op == OpKind::Delete {
        return match row {
            None => (
                Some(RegistryRow::tombstone(&op.kind, &op.id, op.hlc.clone())),
                true,
            ),
            Some(row) => {
                let beats = if row.deleted {
                    hlc_newer(&op.hlc, row.del_hlc.as_deref())
                } else {
                    hlc_newer(&op.hlc, row.max_clock())
                };
                if beats {
                    let mut gone = row.clone();
                    gone.deleted = true;
                    gone.del_hlc = Some(op.hlc.clone());
                    gone.fields.clear();
                    gone.clocks.clear();
                    (Some(gone), true)
                } else {
                    (Some(row.clone()), false)
                }
            }
        };
    }

    let mut base = match row {
        None => {
            if op.op == OpKind::Update {
                return (None, false);
            }
            RegistryRow {
                kind: op.kind.clone(),
                id: op.id.clone(),
                seq: 0,
                deleted: false,
                del_hlc: None,
                fields: BTreeMap::new(),
                clocks: BTreeMap::new(),
            }
        }
        Some(row) if row.deleted => {
            if op.op == OpKind::Update || !hlc_newer(&op.hlc, row.del_hlc.as_deref()) {
                return (Some(row.clone()), false);
            }
            RegistryRow {
                kind: row.kind.clone(),
                id: row.id.clone(),
                seq: row.seq,
                deleted: false,
                del_hlc: row.del_hlc.clone(),
                fields: BTreeMap::new(),
                clocks: BTreeMap::new(),
            }
        }
        Some(row) => row.clone(),
    };

    let mut changed = row.is_none() || (row.is_some_and(|r| r.deleted) && !base.deleted);
    if let Some(set) = &op.set {
        for (key, value) in set {
            let clock = op.clock_for(key);
            if !hlc_newer(clock, base.clocks.get(key).map(String::as_str)) {
                continue;
            }
            if value.is_null() {
                base.fields.remove(key);
            } else {
                base.fields.insert(key.clone(), value.clone());
            }
            base.clocks.insert(key.clone(), clock.to_string());
            changed = true;
        }
    }
    if changed {
        base.deleted = false;
        (Some(base), true)
    } else {
        (Some(base), false)
    }
}

/// The writes that make this row, each with the time it had.
fn op_of(row: &RegistryRow) -> RowOp {
    if row.deleted {
        return RowOp {
            kind: row.kind.clone(),
            id: row.id.clone(),
            op: OpKind::Delete,
            set: None,
            hlc: row
                .del_hlc
                .clone()
                .unwrap_or_else(|| encode_hlc(0, 0, "seed")),
            clocks: None,
        };
    }
    RowOp {
        kind: row.kind.clone(),
        id: row.id.clone(),
        op: OpKind::Upsert,
        set: Some(
            // A field with a time and no value was cleared then.
            (row.clocks.keys().map(|k| (k.clone(), Value::Null)))
                .chain(row.fields.iter().map(|(k, v)| (k.clone(), v.clone())))
                .collect(),
        ),
        hlc: row
            .max_clock()
            .map(str::to_string)
            .unwrap_or_else(|| encode_hlc(0, 0, "seed")),
        clocks: Some(row.clocks.clone()),
    }
}

/// Writes an older version kept apart until an account's server had them.
#[derive(Serialize, Deserialize)]
struct PendingBatch {
    ops: Vec<RowOp>,
}

/// What was only of use with a server, which older versions need to read the file.
#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Synced {
    resync_epoch: u32,
    server_seq: u64,
    gc_floor: u64,
    local_writes: bool,
}
impl Default for Synced {
    fn default() -> Self {
        Self {
            resync_epoch: 1,
            server_seq: 0,
            gc_floor: 0,
            local_writes: true,
        }
    }
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct PersistedState {
    v: u32,
    #[serde(flatten, skip_deserializing)]
    synced: Synced,
    device_id: String,
    clock: HlcClock,
    rows: Vec<RegistryRow>,
    #[serde(default)]
    pending: Vec<PendingBatch>,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct PersistedDelta {
    v: u32,
    #[serde(flatten, skip_deserializing)]
    synced: Synced,
    clock: HlcClock,
    rows: Vec<RegistryRow>,
    #[serde(default)]
    pending: Vec<PendingBatch>,
}

pub struct RegistryDoc {
    device_id: String,
    rows: HashMap<String, HashMap<String, RegistryRow>>,
    clock: HlcClock,
    generation: u64,
    cache: std::sync::Mutex<row_cache::RowCache>,
    unsaved: HashSet<(String, String)>,
    rows_parsed: std::sync::atomic::AtomicU64,
}

impl RegistryDoc {
    pub fn new(device_id: impl Into<String>) -> Self {
        Self {
            device_id: device_id.into(),
            rows: HashMap::new(),
            clock: HlcClock::default(),
            generation: 0,
            cache: std::sync::Mutex::new(row_cache::RowCache::default()),
            unsaved: HashSet::new(),
            rows_parsed: std::sync::atomic::AtomicU64::new(0),
        }
    }

    fn cache_mut(&mut self) -> &mut row_cache::RowCache {
        self.cache.get_mut().unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    fn touch_row(&mut self, kind: &str, id: &str) {
        self.cache_mut().touch(kind, id);
        self.unsaved.insert((kind.to_owned(), id.to_owned()));
    }

    pub fn kind_version(&self, kind: &str) -> u64 {
        self.cache
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .version(kind)
    }

    pub fn rows_parsed(&self) -> u64 {
        self.rows_parsed.load(std::sync::atomic::Ordering::Relaxed)
    }

    pub fn device_id(&self) -> &str {
        &self.device_id
    }

    pub fn generation(&self) -> u64 {
        self.generation
    }

    pub fn to_bytes(&self) -> Result<Vec<u8>, DocError> {
        let rows = self
            .rows
            .values()
            .flat_map(|m| m.values().cloned())
            .collect();
        let state = PersistedState {
            v: 1,
            synced: Synced::default(),
            device_id: self.device_id.clone(),
            clock: self.clock.clone(),
            rows,
            pending: Vec::new(),
        };
        Ok(serde_json::to_vec(&state)?)
    }

    /// The rows written since [`Self::mark_saved`].
    pub fn delta_bytes(&self) -> Result<Vec<u8>, DocError> {
        let rows = (self.unsaved.iter())
            .filter_map(|(kind, id)| self.rows.get(kind)?.get(id).cloned())
            .collect();
        let delta = PersistedDelta {
            v: 1,
            synced: Synced::default(),
            clock: self.clock.clone(),
            rows,
            pending: Vec::new(),
        };
        Ok(serde_json::to_vec(&delta)?)
    }

    pub fn mark_saved(&mut self) {
        self.unsaved.clear();
    }

    pub fn from_saved(
        base: &[u8],
        chain: &[Vec<u8>],
        tail: &[Vec<u8>],
        device_id: &str,
    ) -> Result<(Self, bool), DocError> {
        let state: PersistedState = serde_json::from_slice(base)?;
        let (mut doc, mut pending) = Self::from_state(state, device_id)?;
        let mut saved = chain.iter();
        let mut lost: Vec<&Vec<u8>> = Vec::new();
        for bytes in saved.by_ref() {
            match serde_json::from_slice::<PersistedDelta>(bytes) {
                Ok(delta) if delta.v == 1 => pending = doc.apply_delta(delta),
                _ => {
                    tracing::warn!(deltas = chain.len(), "a registry delta did not decode");
                    lost.push(bytes);
                    break;
                }
            }
        }
        doc.unsaved.clear();
        doc.fold_pending(pending);
        lost.extend(saved.chain(tail));
        // What was saved after the break is still newer than what came before it.
        for bytes in &lost {
            if let Ok(delta) = serde_json::from_slice::<PersistedDelta>(bytes) {
                doc.clock.follow(&delta.clock);
                doc.apply_ops(delta.rows.iter().map(op_of).collect());
                doc.fold_pending(delta.pending);
            }
        }
        Ok((doc, lost.is_empty()))
    }

    fn fold_pending(&mut self, pending: Vec<PendingBatch>) {
        let ops: Vec<RowOp> = pending.into_iter().flat_map(|b| b.ops).collect();
        if !ops.is_empty() {
            tracing::info!(ops = ops.len(), "registry: took in writes an older version kept apart");
            self.apply_ops(ops);
        }
    }

    fn apply_delta(&mut self, delta: PersistedDelta) -> Vec<PendingBatch> {
        self.clock = delta.clock;
        for row in delta.rows {
            self.put(row);
        }
        self.cache_mut().touch_all();
        delta.pending
    }

    pub fn from_bytes(bytes: &[u8], device_id: &str) -> Result<Self, DocError> {
        let state: PersistedState = serde_json::from_slice(bytes)?;
        let (mut doc, pending) = Self::from_state(state, device_id)?;
        doc.fold_pending(pending);
        Ok(doc)
    }

    fn from_state(
        state: PersistedState,
        device_id: &str,
    ) -> Result<(Self, Vec<PendingBatch>), DocError> {
        if state.v != 1 {
            return Err(DocError::Schema(format!(
                "unknown registry snapshot version {}",
                state.v
            )));
        }
        let mut doc = Self::new(device_id);
        doc.clock = state.clock;
        for row in state.rows {
            doc.rows
                .entry(row.kind.clone())
                .or_default()
                .insert(row.id.clone(), row);
        }
        Ok((doc, state.pending))
    }

    fn put(&mut self, row: RegistryRow) {
        self.touch_row(&row.kind, &row.id);
        self.rows
            .entry(row.kind.clone())
            .or_default()
            .insert(row.id.clone(), row);
    }

    fn now_ms() -> i64 {
        Utc::now().timestamp_millis()
    }

    fn next_hlc(&mut self) -> String {
        let device = self.device_id.clone();
        self.clock.next(Self::now_ms(), &device)
    }

    fn apply_ops(&mut self, ops: Vec<RowOp>) {
        if ops.is_empty() {
            return;
        }
        self.generation += 1;
        for op in &ops {
            let row = self.rows.get(&op.kind).and_then(|m| m.get(&op.id));
            if let (Some(next), true) = apply_op(row, op) {
                self.put(next);
            }
        }
    }

    fn write(&mut self, kind: &str, id: &str, op: OpKind, set: BTreeMap<String, Value>) {
        let hlc = self.next_hlc();
        self.apply_ops(vec![RowOp {
            kind: kind.to_string(),
            id: id.to_string(),
            op,
            set: Some(set),
            hlc,
            clocks: None,
        }]);
    }

    fn update_changed(
        &mut self,
        kind: &str,
        id: &str,
        set: BTreeMap<String, Value>,
        same: impl Fn(&str, &Value, &Value) -> bool,
    ) {
        let current = self.row(kind, id);
        let set: BTreeMap<String, Value> = set
            .into_iter()
            .filter(|(key, value)| {
                let now = current
                    .as_ref()
                    .and_then(|row| row.fields.get(key))
                    .unwrap_or(&Value::Null);
                !same(key, now, value)
            })
            .collect();
        if !set.is_empty() {
            self.write(kind, id, OpKind::Update, set);
        }
    }

    fn delete_row_ops(&mut self, keys: &[(&str, &str)]) {
        let hlc = self.next_hlc();
        let ops = keys
            .iter()
            .map(|(kind, id)| RowOp {
                kind: (*kind).to_string(),
                id: (*id).to_string(),
                op: OpKind::Delete,
                set: None,
                hlc: hlc.clone(),
                clocks: None,
            })
            .collect();
        self.apply_ops(ops);
    }

    fn row_or_tombstone(&self, kind: &str, id: &str) -> Option<&RegistryRow> {
        self.rows.get(kind)?.get(id)
    }

    fn row(&self, kind: &str, id: &str) -> Option<&RegistryRow> {
        self.row_or_tombstone(kind, id).filter(|row| !row.deleted)
    }

    fn rows(&self, kind: &str) -> impl Iterator<Item = &RegistryRow> {
        (self.rows.get(kind).into_iter())
            .flat_map(|rows| rows.values())
            .filter(|row| !row.deleted)
    }

    fn parse_row<R: serde::de::DeserializeOwned, T>(
        &self,
        kind: &str,
        row: &RegistryRow,
        convert: fn(R) -> T,
    ) -> Option<T> {
        self.rows_parsed
            .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let value = Value::Object(row.fields.clone().into_iter().collect());
        match serde_json::from_value::<R>(value) {
            Ok(parsed) => Some(convert(parsed)),
            Err(err) => {
                tracing::warn!(kind, row = %row.id, error = %err, "skipping malformed registry row");
                None
            }
        }
    }

    fn read_cached<R, T>(&self, kind: &str, convert: fn(R) -> T) -> Vec<T>
    where
        R: serde::de::DeserializeOwned + 'static,
        T: Clone + Send + std::fmt::Debug + 'static,
    {
        let values = self
            .cache
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .read(
                kind,
                std::any::TypeId::of::<(R, T)>(),
                || {
                    self.rows(kind)
                        .filter_map(|row| {
                            self.parse_row(kind, row, convert).map(|v| (row.id.clone(), v))
                        })
                        .collect()
                },
                |id| {
                    self.row(kind, id)
                        .and_then(|row| self.parse_row(kind, row, convert))
                },
            );
        #[cfg(test)]
        {
            let mut fresh: Vec<String> = self
                .rows(kind)
                .filter_map(|row| {
                    let value = Value::Object(row.fields.clone().into_iter().collect());
                    serde_json::from_value::<R>(value)
                        .ok()
                        .map(|parsed| format!("{:?}", convert(parsed)))
                })
                .collect();
            let mut cached: Vec<String> = values.iter().map(|v| format!("{v:?}")).collect();
            fresh.sort();
            cached.sort();
            assert!(
                fresh == cached,
                "registry read cache for {kind} is stale: a mutation didn't record its rows"
            );
        }
        values
    }

    fn row_exists(&self, kind: &str, id: &str) -> bool {
        self.row(kind, id).is_some()
    }

    pub fn upsert_device(&mut self, device: &Device) -> Result<(), DocError> {
        let set = fields([
            ("id", json!(device.id)),
            ("name", json!(device.name)),
            ("platform", json!(device.platform)),
            ("lastSeenAt", opt_ms(device.last_seen_at)),
            ("createdAt", opt_ms(device.created_at)),
            ("version", opt_str(device.version.as_deref())),
            (
                "cursorSdkVersion",
                opt_str(device.cursor_sdk_version.as_deref()),
            ),
            ("cursorSdkEngineVersion", opt_str(device.version.as_deref())),
            ("capabilities", json!(device.capabilities)),
        ]);
        self.write(KIND_DEVICES, &device.id.clone(), OpKind::Upsert, set);
        Ok(())
    }

    pub fn rename_device(&mut self, device_id: &str, name: &str) -> Result<bool, DocError> {
        if !self.row_exists(KIND_DEVICES, device_id) {
            return Ok(false);
        }
        self.write(
            KIND_DEVICES,
            device_id,
            OpKind::Update,
            fields([("name", json!(name))]),
        );
        Ok(true)
    }

    pub fn delete_device(&mut self, device_id: &str) -> Result<bool, DocError> {
        if !self.row_exists(KIND_DEVICES, device_id) {
            return Ok(false);
        }
        self.delete_row_ops(&[(KIND_DEVICES, device_id)]);
        Ok(true)
    }

    pub fn set_device_last_seen(
        &mut self,
        device_id: &str,
        at: DateTime<Utc>,
    ) -> Result<bool, DocError> {
        if !self.row_exists(KIND_DEVICES, device_id) {
            return Ok(false);
        }
        self.write(
            KIND_DEVICES,
            device_id,
            OpKind::Update,
            fields([("lastSeenAt", json!(at.timestamp_millis()))]),
        );
        Ok(true)
    }

    pub fn device_deleted(&self, id: &str) -> bool {
        self.row_or_tombstone(KIND_DEVICES, id)
            .is_some_and(|r| r.deleted)
    }

    pub fn chat_deleted(&self, chat_id: &str) -> bool {
        self.row_or_tombstone(KIND_CHATS, chat_id)
            .is_some_and(|r| r.deleted)
    }

    pub fn read_devices(&self) -> Result<Vec<Device>, DocError> {
        let mut devices: Vec<Device> = self
            .read_cached::<crate::workspace::RawDevice, Device>(KIND_DEVICES, Device::from);
        devices.sort_by(|a, b| a.id.cmp(&b.id));
        Ok(devices)
    }

    pub fn upsert_space(&mut self, space: &Space) -> Result<(), DocError> {
        let set = fields([
            ("id", json!(space.id)),
            ("deviceId", json!(space.device_id)),
            ("path", json!(space.path)),
            ("name", opt_str(space.name.as_deref())),
            ("gitDetected", json!(space.git_detected)),
            ("gitCheckedAt", opt_ms(space.git_checked_at)),
            ("checkoutId", opt_str(space.checkout_id.as_deref())),
            ("repositoryId", opt_str(space.repository_id.as_deref())),
            ("githubRepo", opt_str(space.github_repo.as_deref())),
            ("createdAt", json!(space.created_at.timestamp_millis())),
        ]);
        let mut set = set;
        if let Some(icon) = &space.icon {
            set.insert("icon".into(), json!(icon));
        }
        if let Some(access) = space.access {
            set.insert("access".into(), json!(access));
        }
        self.write(KIND_SPACES, &space.id.clone(), OpKind::Upsert, set);
        Ok(())
    }

    pub fn space(&self, space_id: &str) -> Result<Option<Space>, DocError> {
        Ok(self.space_with_look(space_id))
    }

    pub fn read_spaces(&self) -> Result<Vec<Space>, DocError> {
        Ok(self.spaces_with_looks())
    }

    pub fn rename_space(&mut self, space_id: &str, name: Option<&str>) -> Result<bool, DocError> {
        Ok(self.write_look_field(space_id, "name", opt_str(name)))
    }

    pub fn set_space_icon(&mut self, space_id: &str, icon: Option<&zeron_proto::SpaceIcon>) -> Result<bool, DocError> {
        let value = icon.map_or(Value::Null, |icon| json!(icon));
        Ok(self.write_look_field(space_id, "icon", value))
    }

    /// Written on this copy of the project alone: a level given on one device says nothing of another.
    pub fn set_space_access(&mut self, space_id: &str, access: Option<zeron_proto::AccessMode>) -> Result<bool, DocError> {
        if !self.row_exists(KIND_SPACES, space_id) {
            return Ok(false);
        }
        let value = access.map_or(Value::Null, |access| json!(access));
        self.write(KIND_SPACES, space_id, OpKind::Update, fields([("access", value)]));
        Ok(true)
    }

    pub fn set_space_git(
        &mut self,
        space_id: &str,
        detected: bool,
        checkout_id: Option<&str>,
        repository_id: Option<&str>,
        github_repo: Option<&str>,
        checked_at: DateTime<Utc>,
    ) -> Result<bool, DocError> {
        if !self.row_exists(KIND_SPACES, space_id) {
            return Ok(false);
        }
        self.write(
            KIND_SPACES,
            space_id,
            OpKind::Update,
            fields([
                ("gitDetected", json!(detected)),
                ("checkoutId", opt_str(checkout_id)),
                ("repositoryId", opt_str(repository_id)),
                ("githubRepo", opt_str(github_repo)),
                ("gitCheckedAt", json!(checked_at.timestamp_millis())),
            ]),
        );
        Ok(true)
    }

    pub fn delete_space(&mut self, space_id: &str) -> Result<DeletedSpace, DocError> {
        let existed = self.row_exists(KIND_SPACES, space_id);
        let chat_ids: Vec<String> = self
            .read_chats()?
            .into_iter()
            .filter(|c| c.space_id.as_deref() == Some(space_id))
            .map(|c| c.id)
            .collect();
        let mut keys: Vec<(&str, &str)> = Vec::with_capacity(chat_ids.len() * 2 + 1);
        for chat_id in &chat_ids {
            keys.push((KIND_CHATS, chat_id));
            keys.push((KIND_SESSIONS, chat_id));
        }
        keys.push((KIND_SPACES, space_id));
        self.delete_row_ops(&keys);
        Ok(DeletedSpace { existed, chat_ids })
    }

    pub fn upsert_chat(&mut self, chat: &Chat) -> Result<(), DocError> {
        let config = match &chat.config {
            Some(config) => serde_json::to_value(config)?,
            None => Value::Null,
        };
        let set = fields([
            ("id", json!(chat.id)),
            ("deviceId", json!(chat.device_id)),
            ("title", opt_str(chat.title.as_deref())),
            ("archived", json!(chat.archived)),
            ("cwd", opt_str(chat.cwd.as_deref())),
            ("branch", opt_str(chat.branch.as_deref())),
            ("checkoutId", opt_str(chat.checkout_id.as_deref())),
            (
                "sourceContext",
                chat.source_context
                    .as_ref()
                    .map(serde_json::to_value)
                    .transpose()?
                    .unwrap_or(Value::Null),
            ),
            ("config", config),
            (
                "lastMessagePreview",
                opt_str(chat.last_message_preview.as_deref()),
            ),
            ("lastMessageAt", opt_ms(chat.last_message_at)),
            ("createdAt", json!(chat.created_at.timestamp_millis())),
            (
                "harnessSessionId",
                opt_str(chat.harness_session_id.as_deref()),
            ),
            (
                "harnessSessionCwd",
                opt_str(chat.harness_session_cwd.as_deref()),
            ),
            (
                "harnessSessionHarness",
                opt_str(chat.harness_session_harness.as_deref()),
            ),
            ("spaceId", opt_str(chat.space_id.as_deref())),
            ("parentChatId", opt_str(chat.parent_chat_id.as_deref())),
            ("lastSeenAt", opt_ms(chat.last_seen_at)),
            (
                "roomGen",
                chat.room_gen.map(|g| json!(g)).unwrap_or(Value::Null),
            ),
            ("parentChatId", opt_str(chat.parent_chat_id.as_deref())),
            ("childKind", opt_str(chat.child_kind.map(zeron_proto::ChildKind::as_str))),
        ]);
        self.write(KIND_CHATS, &chat.id.clone(), OpKind::Upsert, set);
        Ok(())
    }

    pub fn claim_chat(
        &mut self,
        chat_id: &str,
        cwd: Option<&str>,
        space_id: Option<&str>,
        created_at: DateTime<Utc>,
    ) {
        let mut set = fields([
            ("id", json!(chat_id)),
            ("deviceId", json!(self.device_id())),
            ("createdAt", json!(created_at.timestamp_millis())),
        ]);
        if let Some(cwd) = cwd {
            set.insert("cwd".into(), json!(cwd));
        }
        if let Some(space_id) = space_id {
            set.insert("spaceId".into(), json!(space_id));
        }
        self.write(KIND_CHATS, chat_id, OpKind::Upsert, set);
    }

    pub fn set_chat_seen(&mut self, chat_id: &str, at: DateTime<Utc>) -> Result<bool, DocError> {
        let Some(row) = self.row(KIND_CHATS, chat_id) else {
            return Ok(false);
        };
        let current = row.fields.get("lastSeenAt").and_then(Value::as_i64);
        if current.is_some_and(|ms| ms >= at.timestamp_millis()) {
            return Ok(true);
        }
        self.write(
            KIND_CHATS,
            chat_id,
            OpKind::Update,
            fields([("lastSeenAt", json!(at.timestamp_millis()))]),
        );
        Ok(true)
    }

    pub fn set_chat_sleep(
        &mut self,
        chat_id: &str,
        until: Option<DateTime<Utc>>,
        at: DateTime<Utc>,
    ) -> Result<bool, DocError> {
        if !self.row_exists(KIND_CHATS, chat_id) {
            return Ok(false);
        }
        self.write(
            KIND_CHATS,
            chat_id,
            OpKind::Update,
            fields([
                ("sleepUntil", json!(until.map(|t| t.timestamp_millis()))),
                ("sleptAt", json!(until.map(|_| at.timestamp_millis()))),
                ("sleepWokeAt", Value::Null),
            ]),
        );
        Ok(true)
    }

    pub fn wake_chat(&mut self, chat_id: &str, at: DateTime<Utc>) -> Result<bool, DocError> {
        let Some(sleep) = self.chat(chat_id)?.and_then(|c| c.sleep) else {
            return Ok(false);
        };
        if sleep.woke_at.is_some() || sleep.until <= at {
            return Ok(false);
        }
        self.write(
            KIND_CHATS,
            chat_id,
            OpKind::Update,
            fields([("sleepWokeAt", json!(at.timestamp_millis()))]),
        );
        Ok(true)
    }

    pub fn chat(&self, chat_id: &str) -> Result<Option<Chat>, DocError> {
        Ok(self
            .row(KIND_CHATS, chat_id)
            .and_then(|row| row_to::<crate::workspace::RawChat>(&row))
            .map(Chat::from))
    }

    pub fn chat_parent_recorded(&self, chat_id: &str) -> bool {
        self.row(KIND_CHATS, chat_id)
            .is_some_and(|row| row.clocks.contains_key("parentChatId"))
    }

    pub fn read_chats(&self) -> Result<Vec<Chat>, DocError> {
        let mut chats: Vec<Chat> = self
            .read_cached::<crate::workspace::RawChat, Chat>(KIND_CHATS, Chat::from);
        chats.sort_by(|a, b| a.id.cmp(&b.id));
        Ok(chats)
    }

    pub fn rename_chat(&mut self, chat_id: &str, title: &str) -> Result<bool, DocError> {
        if !self.row_exists(KIND_CHATS, chat_id) {
            return Ok(false);
        }
        self.write(
            KIND_CHATS,
            chat_id,
            OpKind::Update,
            fields([("title", json!(title))]),
        );
        Ok(true)
    }

    pub fn set_chat_archived(&mut self, chat_id: &str, archived: bool) -> Result<bool, DocError> {
        if !self.row_exists(KIND_CHATS, chat_id) {
            return Ok(false);
        }
        self.write(
            KIND_CHATS,
            chat_id,
            OpKind::Update,
            fields([("archived", json!(archived))]),
        );
        Ok(true)
    }

    pub fn set_chat_activity(
        &mut self,
        chat_id: &str,
        last_message_at: Option<i64>,
        created_at: Option<i64>,
    ) -> Result<bool, DocError> {
        if !self.row_exists(KIND_CHATS, chat_id) {
            return Ok(false);
        }
        let mut set = BTreeMap::new();
        if let Some(ms) = last_message_at {
            set.insert("lastMessageAt".to_string(), json!(ms));
        }
        if let Some(ms) = created_at {
            set.insert("createdAt".to_string(), json!(ms));
        }
        if !set.is_empty() {
            self.write(KIND_CHATS, chat_id, OpKind::Update, set);
        }
        Ok(true)
    }

    pub fn set_chat_host(&mut self, chat_id: &str, device_id: &str) -> Result<bool, DocError> {
        if !self.row_exists(KIND_CHATS, chat_id) {
            return Ok(false);
        }
        self.write(
            KIND_CHATS,
            chat_id,
            OpKind::Update,
            fields([("deviceId", json!(device_id))]),
        );
        Ok(true)
    }

    pub fn set_chat_room_gen(&mut self, chat_id: &str, room_gen: u32) -> Result<bool, DocError> {
        if !self.row_exists(KIND_CHATS, chat_id) {
            return Ok(false);
        }
        self.update_changed(
            KIND_CHATS,
            chat_id,
            fields([("roomGen", json!(room_gen))]),
            same_value,
        );
        Ok(true)
    }

    pub fn set_chat_branch(&mut self, chat_id: &str, branch: &str) -> Result<bool, DocError> {
        if !self.row_exists(KIND_CHATS, chat_id) {
            return Ok(false);
        }
        self.update_changed(
            KIND_CHATS,
            chat_id,
            fields([("branch", json!(branch))]),
            same_value,
        );
        Ok(true)
    }

    pub fn set_chat_source_context(
        &mut self,
        chat_id: &str,
        context: &zeron_proto::ConversationSourceContext,
    ) -> Result<bool, DocError> {
        if !self.row_exists(KIND_CHATS, chat_id) {
            return Ok(false);
        }
        self.update_changed(
            KIND_CHATS,
            chat_id,
            fields([
                ("sourceContext", serde_json::to_value(context)?),
                ("branch", json!(context.branch)),
                ("checkoutId", json!(context.checkout_id)),
            ]),
            |key, now, next| {
                if key != "sourceContext" {
                    return now == next;
                }
                let observed = |value: &Value| {
                    let mut value = value.clone();
                    if let Some(map) = value.as_object_mut() {
                        map.remove("observedAt");
                    }
                    value
                };
                observed(now) == observed(next)
            },
        );
        Ok(true)
    }

    pub fn set_chat_cwd(&mut self, chat_id: &str, cwd: &str) -> Result<bool, DocError> {
        if !self.row_exists(KIND_CHATS, chat_id) {
            return Ok(false);
        }
        self.update_changed(KIND_CHATS, chat_id, fields([("cwd", json!(cwd))]), same_value);
        Ok(true)
    }

    pub fn set_chat_checkout(
        &mut self,
        chat_id: &str,
        checkout_id: &str,
    ) -> Result<bool, DocError> {
        if !self.row_exists(KIND_CHATS, chat_id) {
            return Ok(false);
        }
        self.update_changed(
            KIND_CHATS,
            chat_id,
            fields([("checkoutId", json!(checkout_id))]),
            same_value,
        );
        Ok(true)
    }

    pub fn set_chat_config(
        &mut self,
        chat_id: &str,
        config: &ChatConfig,
    ) -> Result<bool, DocError> {
        if !self.row_exists(KIND_CHATS, chat_id) {
            return Ok(false);
        }
        let value = serde_json::to_value(config)?;
        self.write(
            KIND_CHATS,
            chat_id,
            OpKind::Update,
            fields([("config", value)]),
        );
        Ok(true)
    }

    pub fn set_chat_harness_session(
        &mut self,
        chat_id: &str,
        session_id: &str,
        cwd: &str,
        harness: Option<&str>,
    ) -> Result<bool, DocError> {
        if !self.row_exists(KIND_CHATS, chat_id) {
            return Ok(false);
        }
        self.update_changed(
            KIND_CHATS,
            chat_id,
            fields([
                ("harnessSessionId", json!(session_id)),
                ("harnessSessionCwd", json!(cwd)),
                ("harnessSessionHarness", opt_str(harness)),
            ]),
            same_value,
        );
        Ok(true)
    }

    pub fn set_chat_last_message(
        &mut self,
        chat_id: &str,
        preview: &str,
        at: DateTime<Utc>,
    ) -> Result<bool, DocError> {
        if !self.row_exists(KIND_CHATS, chat_id) {
            return Ok(false);
        }
        self.write(
            KIND_CHATS,
            chat_id,
            OpKind::Update,
            fields([
                ("lastMessagePreview", json!(preview)),
                ("lastMessageAt", json!(at.timestamp_millis())),
            ]),
        );
        Ok(true)
    }

    pub fn delete_chat(&mut self, chat_id: &str) -> Result<bool, DocError> {
        let existed = self.row_exists(KIND_CHATS, chat_id);
        self.delete_row_ops(&[(KIND_CHATS, chat_id), (KIND_SESSIONS, chat_id)]);
        Ok(existed)
    }

    pub fn upsert_session(&mut self, session: &Session) -> Result<(), DocError> {
        let set = fields([
            ("chatId", json!(session.chat_id)),
            ("deviceId", json!(session.device_id)),
            ("status", serde_json::to_value(session.status)?),
            ("lastCompletedTurn", json!(session.last_completed_turn)),
            ("lastTurnOutcome", json!(session.last_turn_outcome)),
            (
                "terminalActivity",
                serde_json::to_value(&session.terminal_activity)?,
            ),
            ("startedAt", opt_ms(session.started_at)),
            ("updatedAt", json!(session.updated_at.timestamp_millis())),
            ("runningSubagents", json!(session.running_subagents)),
            (
                "backgroundTasks",
                serde_json::to_value(synced_background_tasks(&session.background_tasks))?,
            ),
            (
                "waiting",
                serde_json::to_value(session.waiting.as_ref().map(synced_waiting))?,
            ),
            ("blockedOnWait", json!(session.blocked_on_wait)),
        ]);
        self.write(KIND_SESSIONS, &session.chat_id.clone(), OpKind::Upsert, set);
        Ok(())
    }

    pub fn read_sessions(&self) -> Result<Vec<Session>, DocError> {
        let mut sessions: Vec<Session> = self
            .read_cached::<crate::workspace::RawSession, Session>(KIND_SESSIONS, Session::from);
        sessions.sort_by(|a, b| a.chat_id.cmp(&b.chat_id));
        Ok(sessions)
    }

    pub fn sidebar_preferences(&self) -> Option<SidebarPreferences> {
        self.sidebar_pins_initialized().then(|| SidebarPreferences {
            sections: self.sidebar_sections(),
            pinned_session_ids: self
                .ordered_sidebar_pins()
                .into_iter()
                .map(|(id, _)| id)
                .collect(),
        })
    }

    pub fn reconcile_sidebar_pins(&mut self, authoritative: bool) -> Result<bool, DocError> {
        if !authoritative {
            return Ok(false);
        }
        let chats = self.read_chats()?;
        self.reconcile_sidebar_pins_with(authoritative, chats.iter().map(|c| c.id.as_str()))
    }

    pub fn reconcile_sidebar_pins_with<'a>(
        &mut self,
        authoritative: bool,
        chat_ids: impl Iterator<Item = &'a str>,
    ) -> Result<bool, DocError> {
        if !authoritative {
            return Ok(false);
        }
        let initialized = self.sidebar_pins_initialized();
        self.initialize_sidebar_pins();
        let known: std::collections::HashSet<String> = chat_ids.map(str::to_owned).collect();
        let removed: Vec<_> = self
            .ordered_sidebar_pins()
            .into_iter()
            .filter(|(id, _)| !known.contains(id))
            .collect();
        for (id, _) in &removed {
            self.change_sidebar_pin(&zeron_proto::SidebarPinChange::Unpin {
                session_id: id.clone(),
            })?;
        }
        Ok(!initialized || !removed.is_empty())
    }

    pub fn read_all(&self) -> Result<WorkspaceState, DocError> {
        Ok(WorkspaceState {
            devices: self.read_devices()?,
            spaces: self.read_spaces()?,
            chats: self.read_chats()?,
            sessions: self.read_sessions()?,
        })
    }

    pub fn seed_from_workspace(&mut self, state: &WorkspaceState) -> Result<usize, DocError> {
        let mut ops: Vec<RowOp> = Vec::new();
        let mut seed = |kind: &str, id: &str, ms: i64, set: BTreeMap<String, Value>| {
            ops.push(RowOp {
                kind: kind.to_string(),
                id: id.to_string(),
                op: OpKind::Upsert,
                set: Some(set),
                hlc: encode_hlc(ms.max(1), 0, "migration"),
                clocks: None,
            });
        };
        for device in &state.devices {
            let ms = newest(&[device.last_seen_at, device.created_at]);
            seed(
                KIND_DEVICES,
                &device.id,
                ms,
                fields([
                    ("id", json!(device.id)),
                    ("name", json!(device.name)),
                    ("platform", json!(device.platform)),
                    ("lastSeenAt", opt_ms(device.last_seen_at)),
                    ("createdAt", opt_ms(device.created_at)),
                    ("version", opt_str(device.version.as_deref())),
                    (
                        "cursorSdkVersion",
                        opt_str(device.cursor_sdk_version.as_deref()),
                    ),
                    ("cursorSdkEngineVersion", opt_str(device.version.as_deref())),
                    ("capabilities", json!(device.capabilities)),
                ]),
            );
        }
        for space in &state.spaces {
            let ms = newest(&[space.git_checked_at, Some(space.created_at)]);
            seed(
                KIND_SPACES,
                &space.id,
                ms,
                fields([
                    ("id", json!(space.id)),
                    ("deviceId", json!(space.device_id)),
                    ("path", json!(space.path)),
                    ("name", opt_str(space.name.as_deref())),
                    ("gitDetected", json!(space.git_detected)),
                    ("gitCheckedAt", opt_ms(space.git_checked_at)),
                    ("checkoutId", opt_str(space.checkout_id.as_deref())),
                    ("repositoryId", opt_str(space.repository_id.as_deref())),
                    ("githubRepo", opt_str(space.github_repo.as_deref())),
                    ("createdAt", json!(space.created_at.timestamp_millis())),
                ]),
            );
        }
        for chat in &state.chats {
            let ms = newest(&[
                chat.last_message_at,
                chat.last_seen_at,
                Some(chat.created_at),
            ]);
            let config = match &chat.config {
                Some(config) => serde_json::to_value(config)?,
                None => Value::Null,
            };
            seed(
                KIND_CHATS,
                &chat.id,
                ms,
                fields([
                    ("id", json!(chat.id)),
                    ("deviceId", json!(chat.device_id)),
                    ("title", opt_str(chat.title.as_deref())),
                    ("archived", json!(chat.archived)),
                    ("cwd", opt_str(chat.cwd.as_deref())),
                    ("branch", opt_str(chat.branch.as_deref())),
                    ("checkoutId", opt_str(chat.checkout_id.as_deref())),
                    ("config", config),
                    (
                        "lastMessagePreview",
                        opt_str(chat.last_message_preview.as_deref()),
                    ),
                    ("lastMessageAt", opt_ms(chat.last_message_at)),
                    ("createdAt", json!(chat.created_at.timestamp_millis())),
                    (
                        "harnessSessionId",
                        opt_str(chat.harness_session_id.as_deref()),
                    ),
                    (
                        "harnessSessionCwd",
                        opt_str(chat.harness_session_cwd.as_deref()),
                    ),
                    (
                        "harnessSessionHarness",
                        opt_str(chat.harness_session_harness.as_deref()),
                    ),
                    ("spaceId", opt_str(chat.space_id.as_deref())),
                    ("parentChatId", opt_str(chat.parent_chat_id.as_deref())),
                    ("lastSeenAt", opt_ms(chat.last_seen_at)),
                    ("parentChatId", opt_str(chat.parent_chat_id.as_deref())),
                    ("childKind", opt_str(chat.child_kind.map(zeron_proto::ChildKind::as_str))),
                ]),
            );
        }
        for session in &state.sessions {
            let ms = newest(&[Some(session.updated_at), session.started_at]);
            seed(
                KIND_SESSIONS,
                &session.chat_id,
                ms,
                fields([
                    ("chatId", json!(session.chat_id)),
                    ("deviceId", json!(session.device_id)),
                    ("status", serde_json::to_value(session.status)?),
                    ("lastCompletedTurn", json!(session.last_completed_turn)),
                    ("lastTurnOutcome", json!(session.last_turn_outcome)),
                    (
                        "terminalActivity",
                        serde_json::to_value(&session.terminal_activity)?,
                    ),
                    ("startedAt", opt_ms(session.started_at)),
                    ("updatedAt", json!(session.updated_at.timestamp_millis())),
                    ("runningSubagents", json!(session.running_subagents)),
                ]),
            );
        }
        let count = ops.len();
        for chunk in ops.chunks(400) {
            self.apply_ops(chunk.to_vec());
        }
        Ok(count)
    }
}

/// `s` cut to at most `max` bytes at a char boundary, marked with "…" when
/// anything was cut.
fn cut_str(s: &str, max: usize) -> String {
    if s.len() <= max {
        return s.to_owned();
    }
    let mut end = max.saturating_sub('…'.len_utf8());
    while !s.is_char_boundary(end) {
        end -= 1;
    }
    format!("{}…", &s[..end])
}

pub const SYNCED_TASK_COMMAND_BYTES: usize = 512;
pub const SYNCED_TASK_DESCRIPTION_BYTES: usize = 256;

fn synced_background_tasks(tasks: &[zeron_proto::BackgroundTask]) -> Vec<zeron_proto::BackgroundTask> {
    tasks
        .iter()
        .map(|task| {
            let mut task = task.clone();
            task.description = task
                .description
                .filter(|d| *d != task.command)
                .map(|d| cut_str(&d, SYNCED_TASK_DESCRIPTION_BYTES));
            task.command = cut_str(&task.command, SYNCED_TASK_COMMAND_BYTES);
            task
        })
        .collect()
}

pub const SYNCED_WAITING_LABEL_BYTES: usize = SYNCED_TASK_COMMAND_BYTES;

fn synced_waiting(waiting: &zeron_proto::SessionWaiting) -> zeron_proto::SessionWaiting {
    let mut waiting = waiting.clone();
    for on in &mut waiting.on {
        on.label = cut_str(&on.label, SYNCED_WAITING_LABEL_BYTES);
    }
    waiting
}

fn fields<const N: usize>(entries: [(&str, Value); N]) -> BTreeMap<String, Value> {
    entries
        .into_iter()
        .map(|(k, v)| (k.to_string(), v))
        .collect()
}

fn same_value(_key: &str, now: &Value, next: &Value) -> bool {
    now == next
}

fn opt_str(value: Option<&str>) -> Value {
    match value {
        Some(v) => json!(v),
        None => Value::Null,
    }
}

fn opt_ms(value: Option<DateTime<Utc>>) -> Value {
    match value {
        Some(at) => json!(at.timestamp_millis()),
        None => Value::Null,
    }
}

fn newest(candidates: &[Option<DateTime<Utc>>]) -> i64 {
    candidates
        .iter()
        .flatten()
        .map(|at| at.timestamp_millis())
        .max()
        .unwrap_or(1)
}

fn row_to<T: serde::de::DeserializeOwned>(row: &RegistryRow) -> Option<T> {
    let value = Value::Object(row.fields.clone().into_iter().collect());
    match serde_json::from_value::<T>(value) {
        Ok(parsed) => Some(parsed),
        Err(err) => {
            tracing::warn!(kind = %row.kind, row = %row.id, error = %err, "skipping malformed registry row");
            None
        }
    }
}

#[cfg(test)]
mod tests;
