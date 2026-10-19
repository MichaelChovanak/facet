//! Persistence: committed social transactions go to a [`Store`] in order;
//! the store reports what it has durably acknowledged.
//!
//! - [`MemoryStore`]: everything in memory (tests, headless runs).
//! - [`SqliteStore`]: one ordered writer thread owning the SQLite
//!   connection. The game thread never touches SQLite: it hands over
//!   messages through a bounded queue and polls for acknowledgements. A
//!   full queue is backpressure (the caller stops producing), never an
//!   unbounded backlog. Each batch of committed transactions and their
//!   projection rows is one SQL transaction. A crash may lose what was not
//!   yet acknowledged; nothing unacknowledged is ever reported saved.
//!
//! The session database is the recording: the initial snapshot, every
//! committed input with the step it followed, projections (events,
//! exposures, revisions, other changes), state-hash checkpoints, reasoning
//! outcomes and the budget ledger. [`replay`] runs it back through the
//! reducer with no provider.
//!
//! Saves are separate SQLite files written to `<path>.tmp` and renamed into
//! place only when complete, so a failed save never replaces the last good
//! one.

use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, SyncSender, TryRecvError, TrySendError, sync_channel};

use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};

use super::events::{Change, Input, SCHEMA_VERSION};
use super::ids::Seq;
use super::reasoning::budget::SavedLedger;
use super::sim::Sim;

/// Version of the save-file layout (meta + JSON payload).
pub const SAVE_SCHEMA: u32 = 1;
/// Version of the session (recording) database layout.
pub const SESSION_SCHEMA: u32 = 1;

/// One committed social transaction.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Committed {
    /// Its position in the session (1, 2, ...).
    pub n: u64,
    /// The last sequence number it allocated.
    pub seq: Seq,
    /// The step it was applied after (replay applies it at the same point).
    pub tick: u64,
    pub input: Input,
    pub changes: Vec<Change>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StoreError {
    /// The writer queue is full: stop producing until it drains.
    Backpressure,
    /// The store failed; the message says how.
    Failed(String),
}

/// A transaction the store did not take, handed back with the reason.
#[derive(Debug)]
pub struct Refused {
    pub error: StoreError,
    pub tx: Committed,
}

/// Everything in a save file.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SaveFile {
    pub save_schema: u32,
    pub record_schema: u32,
    pub config_version: u32,
    pub saved_wall_ms: Option<u64>,
    pub scenario: String,
    pub seed: u64,
    pub sim: Sim,
    pub ledger: SavedLedger,
    /// The last committed transaction included.
    pub through: u64,
}

/// Non-transaction work for the writer, in order with the transactions.
#[derive(Clone, Debug)]
pub enum Control {
    /// The session's starting state (recordings replay from it).
    Initial { state: String },
    /// After transaction `n`: with `state`, the full social-state hash
    /// (costly: sessions' start and end, saves); without, the writer records
    /// its rolling hash of every transaction so far (free on the game thread).
    Checkpoint { n: u64, tick: u64, state: Option<u64> },
    /// A reasoning outcome (accepted, rejected and why, failed, late).
    Outcome { job: u32, tick: u64, kind: String, detail: String },
    /// The budget ledger, as of now (survives restarts).
    Budget { ledger: String },
    /// Write a save file, after everything queued before it.
    Save { id: u64, path: PathBuf, payload: String, meta: Vec<(String, String)> },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StoreEvent {
    Acknowledged(Seq),
    Saved { id: u64, result: Result<PathBuf, String> },
    Failed(String),
}

pub trait Store: Send + Sync {
    /// Queue a committed transaction (in order). A refusal hands it back:
    /// on `Backpressure`, offer it again once the queue drains.
    fn append(&mut self, tx: Committed) -> Result<(), Refused>;
    /// Queue other work (in order with transactions).
    fn control(&mut self, c: Control) -> Result<(), StoreError>;
    /// The highest sequence number durably written.
    fn acknowledged(&self) -> Seq;
    /// Messages handed over but not yet written.
    fn pending(&self) -> usize;
    /// Collect acknowledgements and errors from the writer (non-blocking).
    fn poll(&mut self) -> Vec<StoreEvent>;
    /// At shutdown: write everything queued and fold the write-ahead log
    /// into the database file, so the file alone is the whole recording.
    /// Blocks (up to `wait`); call it only when the game is ending.
    fn finish(&mut self, _wait: std::time::Duration) -> Result<(), String> {
        Ok(())
    }
}

/// Everything kept in memory; acknowledged at once. Saves are written
/// synchronously (tests and headless tools only).
#[derive(Default)]
pub struct MemoryStore {
    pub log: Vec<Committed>,
    pub controls: Vec<Control>,
    events: Vec<StoreEvent>,
}

impl Store for MemoryStore {
    fn append(&mut self, tx: Committed) -> Result<(), Refused> {
        self.events.push(StoreEvent::Acknowledged(tx.seq));
        self.log.push(tx);
        Ok(())
    }
    fn control(&mut self, c: Control) -> Result<(), StoreError> {
        if let Control::Save { id, path, payload, meta } = &c {
            let r = write_save(path, payload, meta).map(|_| path.clone());
            self.events.push(StoreEvent::Saved { id: *id, result: r });
        }
        self.controls.push(c);
        Ok(())
    }
    fn acknowledged(&self) -> Seq {
        self.log.last().map_or(Seq(0), |t| t.seq)
    }
    fn pending(&self) -> usize {
        0
    }
    fn poll(&mut self) -> Vec<StoreEvent> {
        std::mem::take(&mut self.events)
    }
}

enum Msg {
    Tx(Box<Committed>),
    Control(Control),
    Finish,
}

enum WriterEvent {
    Finished(Result<(), String>),
    Ack(Seq),
    Saved { id: u64, result: Result<PathBuf, String> },
    Failed(String),
    Written(u64),
}

/// Test hook: make the writer fail on its n-th message.
#[derive(Clone, Copy, Debug, Default)]
pub struct FailAfter(pub Option<u64>);

pub struct SqliteStore {
    tx: SyncSender<Msg>,
    /// (In a mutex only so the store can live in a Bevy resource.)
    events: std::sync::Mutex<Receiver<WriterEvent>>,
    acked: Seq,
    sent: u64,
    written: u64,
    failed: Option<String>,
    pub path: PathBuf,
}

const SESSION_TABLES: &str = "
CREATE TABLE IF NOT EXISTS meta (key TEXT PRIMARY KEY, value TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS initial (id INTEGER PRIMARY KEY CHECK (id = 1), state TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS tx (n INTEGER PRIMARY KEY, seq INTEGER NOT NULL, tick INTEGER NOT NULL, input TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS events (id INTEGER PRIMARY KEY, n INTEGER NOT NULL, seq INTEGER NOT NULL, at INTEGER NOT NULL, kind TEXT NOT NULL, record TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS exposures (id INTEGER PRIMARY KEY, n INTEGER NOT NULL, recipient INTEGER NOT NULL, at INTEGER NOT NULL, channel TEXT NOT NULL, record TEXT NOT NULL);
CREATE INDEX IF NOT EXISTS exposures_by_recipient ON exposures (recipient, at);
CREATE TABLE IF NOT EXISTS revisions (id INTEGER PRIMARY KEY, n INTEGER NOT NULL, agent INTEGER NOT NULL, prop TEXT NOT NULL, after REAL NOT NULL, record TEXT NOT NULL);
CREATE INDEX IF NOT EXISTS revisions_by_agent ON revisions (agent);
CREATE TABLE IF NOT EXISTS changes (id INTEGER PRIMARY KEY AUTOINCREMENT, n INTEGER NOT NULL, kind TEXT NOT NULL, record TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS checkpoints (n INTEGER PRIMARY KEY, tick INTEGER NOT NULL, hash TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS outcomes (id INTEGER PRIMARY KEY AUTOINCREMENT, job INTEGER NOT NULL, tick INTEGER NOT NULL, kind TEXT NOT NULL, detail TEXT NOT NULL);
";

fn change_kind(c: &Change) -> &'static str {
    match c {
        Change::Event(_) => "event",
        Change::Evidence(_) => "evidence",
        Change::Claim(_) => "claim",
        Change::Exposure(_) => "exposure",
        Change::Revision(_) => "revision",
        Change::Effect(_) => "effect",
        Change::Tx(_) => "transaction",
        Change::Offer(_) => "offer",
        Change::Commitment(_) => "commitment",
        Change::Ballot(_) => "ballot",
        Change::Policy(_) => "policy",
        Change::Public(_) => "public",
        Change::Episode(_) => "episode",
        Change::Job(_) => "job",
        Change::Intent { .. } => "intent",
        Change::Speech { .. } => "speech",
        Change::Rejected { .. } => "rejected",
    }
}

fn sql_err(e: impl std::fmt::Display) -> String {
    format!("sqlite: {e}")
}

/// Write a save file: a fresh SQLite file at `path.tmp`, renamed into
/// place once complete.
pub fn write_save(path: &Path, payload: &str, meta: &[(String, String)]) -> Result<(), String> {
    let tmp = path.with_extension("tmp");
    let _ = std::fs::remove_file(&tmp);
    if let Some(dir) = path.parent()
        && !dir.as_os_str().is_empty()
    {
        std::fs::create_dir_all(dir).map_err(|e| format!("save folder: {e}"))?;
    }
    {
        let db = Connection::open(&tmp).map_err(sql_err)?;
        db.execute_batch("CREATE TABLE meta (key TEXT PRIMARY KEY, value TEXT NOT NULL); CREATE TABLE save (id INTEGER PRIMARY KEY CHECK (id = 1), payload TEXT NOT NULL);").map_err(sql_err)?;
        let t = db.unchecked_transaction().map_err(sql_err)?;
        t.execute("INSERT INTO meta (key, value) VALUES ('save_schema', ?1)", params![SAVE_SCHEMA.to_string()]).map_err(sql_err)?;
        for (k, v) in meta {
            t.execute("INSERT OR REPLACE INTO meta (key, value) VALUES (?1, ?2)", params![k, v]).map_err(sql_err)?;
        }
        t.execute("INSERT INTO save (id, payload) VALUES (1, ?1)", params![payload]).map_err(sql_err)?;
        t.commit().map_err(sql_err)?;
        db.close().map_err(|(_, e)| sql_err(e))?;
    }
    std::fs::rename(&tmp, path).map_err(|e| format!("could not move the save into place: {e}"))
}

/// Read a save file, refusing an unsupported layout or record version.
pub fn read_save(path: &Path) -> Result<SaveFile, String> {
    let db = Connection::open_with_flags(path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY).map_err(sql_err)?;
    let version: Option<String> = db.query_row("SELECT value FROM meta WHERE key = 'save_schema'", [], |r| r.get(0)).optional().map_err(|e| format!("not a settlement save: {e}"))?;
    let version: u32 = version.ok_or("not a settlement save (no save_schema)")?.parse().map_err(|_| "corrupt save_schema")?;
    if version != SAVE_SCHEMA {
        return Err(format!("unsupported save version {version} (this build reads {SAVE_SCHEMA})"));
    }
    let payload: String = db.query_row("SELECT payload FROM save WHERE id = 1", [], |r| r.get(0)).map_err(|e| format!("corrupt save: {e}"))?;
    let save: SaveFile = serde_json::from_str(&payload).map_err(|e| format!("corrupt save payload: {e}"))?;
    if save.record_schema != SCHEMA_VERSION {
        return Err(format!("unsupported record version {} (this build reads {SCHEMA_VERSION})", save.record_schema));
    }
    Ok(save)
}

/// The rolling transcript hash: every committed transaction's input and
/// changes, in order. Two runs with equal transcripts made the same social
/// mutations in the same order.
pub fn roll(h: u64, input: &Input, changes: &[Change]) -> u64 {
    let mut x = h ^ 0xcbf2_9ce4_8422_2325;
    let mut feed = |bytes: &[u8]| {
        for &b in bytes {
            x ^= b as u64;
            x = x.wrapping_mul(0x0100_0000_01b3);
        }
    };
    feed(serde_json::to_string(input).unwrap_or_default().as_bytes());
    feed(serde_json::to_string(changes).unwrap_or_default().as_bytes());
    x
}

fn short_kind(debug: String) -> String {
    debug.split([' ', '{', '(']).next().unwrap_or("").to_string()
}

fn write_batch(db: &mut Connection, batch: &[Msg], transcript: &mut u64) -> Result<(), String> {
    let t = db.transaction().map_err(sql_err)?;
    let json = |v: &dyn erased::Json| v.json();
    for m in batch {
        match m {
            Msg::Tx(c) => {
                *transcript = roll(*transcript, &c.input, &c.changes);
                let n = c.n as i64;
                t.execute("INSERT INTO tx (n, seq, tick, input) VALUES (?1, ?2, ?3, ?4)", params![n, c.seq.0 as i64, c.tick as i64, json(&c.input)?]).map_err(sql_err)?;
                for ch in &c.changes {
                    let record = json(ch)?;
                    match ch {
                        Change::Event(e) => {
                            t.execute("INSERT INTO events (id, n, seq, at, kind, record) VALUES (?1, ?2, ?3, ?4, ?5, ?6)", params![e.id.0 as i64, n, e.seq.0 as i64, e.at.0, short_kind(format!("{:?}", e.kind)), record]).map_err(sql_err)?;
                        }
                        Change::Exposure(x) => {
                            t.execute("INSERT INTO exposures (id, n, recipient, at, channel, record) VALUES (?1, ?2, ?3, ?4, ?5, ?6)", params![x.id.0 as i64, n, x.recipient.0 as i64, x.at.0, format!("{:?}", x.channel), record]).map_err(sql_err)?;
                        }
                        Change::Revision(r) => {
                            t.execute("INSERT INTO revisions (id, n, agent, prop, after, record) VALUES (?1, ?2, ?3, ?4, ?5, ?6)", params![r.id.0 as i64, n, r.agent.0 as i64, format!("{:?}", r.prop), r.after as f64, record]).map_err(sql_err)?;
                        }
                        other => {
                            t.execute("INSERT INTO changes (n, kind, record) VALUES (?1, ?2, ?3)", params![n, change_kind(other), record]).map_err(sql_err)?;
                        }
                    }
                }
            }
            Msg::Control(Control::Initial { state }) => {
                t.execute("INSERT OR REPLACE INTO initial (id, state) VALUES (1, ?1)", params![state]).map_err(sql_err)?;
            }
            Msg::Control(Control::Checkpoint { n, tick, state }) => {
                // "t:<hash>" a transcript checkpoint, "s:<hash>" a full state one.
                let hash = match state {
                    Some(h) => format!("s:{h:016x}"),
                    None => format!("t:{:016x}", *transcript),
                };
                let key = if state.is_some() { -(*n as i64) - 1 } else { *n as i64 };
                t.execute("INSERT OR REPLACE INTO checkpoints (n, tick, hash) VALUES (?1, ?2, ?3)", params![key, *tick as i64, hash]).map_err(sql_err)?;
            }
            Msg::Control(Control::Outcome { job, tick, kind, detail }) => {
                t.execute("INSERT INTO outcomes (job, tick, kind, detail) VALUES (?1, ?2, ?3, ?4)", params![*job as i64, *tick as i64, kind, detail]).map_err(sql_err)?;
            }
            Msg::Control(Control::Budget { ledger }) => {
                t.execute("INSERT OR REPLACE INTO meta (key, value) VALUES ('budget_ledger', ?1)", params![ledger]).map_err(sql_err)?;
            }
            Msg::Control(Control::Save { .. }) | Msg::Finish => {}
        }
    }
    t.commit().map_err(sql_err)
}

mod erased {
    pub trait Json {
        fn json(&self) -> Result<String, String>;
    }
    impl<T: serde::Serialize> Json for T {
        fn json(&self) -> Result<String, String> {
            serde_json::to_string(self).map_err(|e| e.to_string())
        }
    }
}

impl SqliteStore {
    /// Open (or create) a session database and start its writer, with room
    /// for `capacity` queued messages.
    pub fn open(path: &Path, capacity: usize, meta: Vec<(String, String)>, fail: FailAfter) -> Result<Self, String> {
        if let Some(dir) = path.parent()
            && !dir.as_os_str().is_empty()
        {
            std::fs::create_dir_all(dir).map_err(|e| format!("session folder: {e}"))?;
        }
        let mut db = Connection::open(path).map_err(sql_err)?;
        db.execute_batch("PRAGMA journal_mode = WAL; PRAGMA synchronous = NORMAL;").map_err(sql_err)?;
        db.execute_batch(SESSION_TABLES).map_err(sql_err)?;
        {
            let t = db.transaction().map_err(sql_err)?;
            t.execute("INSERT OR REPLACE INTO meta (key, value) VALUES ('session_schema', ?1)", params![SESSION_SCHEMA.to_string()]).map_err(sql_err)?;
            t.execute("INSERT OR REPLACE INTO meta (key, value) VALUES ('record_schema', ?1)", params![SCHEMA_VERSION.to_string()]).map_err(sql_err)?;
            for (k, v) in &meta {
                t.execute("INSERT OR REPLACE INTO meta (key, value) VALUES (?1, ?2)", params![k, v]).map_err(sql_err)?;
            }
            t.commit().map_err(sql_err)?;
        }
        let (tx, rx) = sync_channel::<Msg>(capacity);
        let (etx, events) = std::sync::mpsc::channel();
        std::thread::Builder::new()
            .name("settlement-writer".into())
            .spawn(move || {
                let mut count: u64 = 0;
                let mut transcript: u64 = 0;
                while let Ok(first) = rx.recv() {
                    // Batch whatever else is already queued, in order; a
                    // save closes its batch so it follows what came before.
                    let mut batch = vec![first];
                    while batch.len() < 512 && !matches!(batch.last(), Some(Msg::Control(Control::Save { .. }) | Msg::Finish)) {
                        match rx.try_recv() {
                            Ok(m) => batch.push(m),
                            Err(_) => break,
                        }
                    }
                    count += batch.len() as u64;
                    if fail.0.is_some_and(|f| count >= f) {
                        let _ = etx.send(WriterEvent::Failed("the writer failed (injected fault)".into()));
                        return;
                    }
                    if let Err(e) = write_batch(&mut db, &batch, &mut transcript) {
                        let _ = etx.send(WriterEvent::Failed(e));
                        return;
                    }
                    let last = batch.iter().filter_map(|m| if let Msg::Tx(c) = m { Some(c.seq) } else { None }).max();
                    let n = batch.len() as u64;
                    if let Some(seq) = last {
                        let _ = etx.send(WriterEvent::Ack(seq));
                    }
                    let mut finish = false;
                    for m in batch {
                        match m {
                            Msg::Control(Control::Save { id, path, payload, meta }) => {
                                let r = write_save(&path, &payload, &meta).map(|_| path.clone());
                                let _ = etx.send(WriterEvent::Saved { id, result: r });
                            }
                            Msg::Finish => finish = true,
                            _ => {}
                        }
                    }
                    let _ = etx.send(WriterEvent::Written(n));
                    if finish {
                        let r = db.execute_batch("PRAGMA wal_checkpoint(TRUNCATE); PRAGMA journal_mode = DELETE;").map_err(sql_err);
                        let _ = etx.send(WriterEvent::Finished(r));
                        return;
                    }
                }
            })
            .map_err(|e| format!("writer thread: {e}"))?;
        Ok(Self { tx, events: std::sync::Mutex::new(events), acked: Seq(0), sent: 0, written: 0, failed: None, path: path.to_path_buf() })
    }

    fn send(&mut self, m: Msg) -> Result<(), (StoreError, Msg)> {
        if let Some(f) = &self.failed {
            return Err((StoreError::Failed(f.clone()), m));
        }
        match self.tx.try_send(m) {
            Ok(()) => {
                self.sent += 1;
                Ok(())
            }
            Err(TrySendError::Full(m)) => Err((StoreError::Backpressure, m)),
            Err(TrySendError::Disconnected(m)) => Err((StoreError::Failed(self.failed.clone().unwrap_or_else(|| "the writer stopped".into())), m)),
        }
    }
}

impl Store for SqliteStore {
    fn append(&mut self, tx: Committed) -> Result<(), Refused> {
        self.send(Msg::Tx(Box::new(tx))).map_err(|(error, m)| Refused {
            error,
            tx: match m {
                Msg::Tx(c) => *c,
                Msg::Control(_) | Msg::Finish => unreachable!(),
            },
        })
    }
    fn control(&mut self, c: Control) -> Result<(), StoreError> {
        self.send(Msg::Control(c)).map_err(|(e, _)| e)
    }
    fn acknowledged(&self) -> Seq {
        self.acked
    }
    fn pending(&self) -> usize {
        (self.sent - self.written) as usize
    }
    fn finish(&mut self, wait: std::time::Duration) -> Result<(), String> {
        if let Some(f) = &self.failed {
            return Err(f.clone());
        }
        // Blocking send: the queue may be full of the last transactions.
        self.tx.send(Msg::Finish).map_err(|_| "the writer stopped".to_string())?;
        let events = self.events.lock().unwrap();
        let until = std::time::Instant::now() + wait;
        loop {
            let left = until.saturating_duration_since(std::time::Instant::now());
            match events.recv_timeout(left) {
                Ok(WriterEvent::Finished(r)) => return r,
                Ok(WriterEvent::Ack(s)) => self.acked = self.acked.max(s),
                Ok(WriterEvent::Written(n)) => self.written += n,
                Ok(WriterEvent::Failed(f)) => return Err(f),
                Ok(WriterEvent::Saved { .. }) => {}
                Err(_) => return Err("the writer didn't finish in time".into()),
            }
        }
    }
    fn poll(&mut self) -> Vec<StoreEvent> {
        let mut out = Vec::new();
        let events = self.events.lock().unwrap();
        loop {
            match events.try_recv() {
                Ok(WriterEvent::Ack(s)) => {
                    self.acked = self.acked.max(s);
                    out.push(StoreEvent::Acknowledged(s));
                }
                Ok(WriterEvent::Written(n)) => self.written += n,
                Ok(WriterEvent::Finished(_)) => {}
                Ok(WriterEvent::Saved { id, result }) => out.push(StoreEvent::Saved { id, result }),
                Ok(WriterEvent::Failed(f)) => {
                    self.failed = Some(f.clone());
                    out.push(StoreEvent::Failed(f));
                }
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => {
                    if self.failed.is_none() {
                        self.failed = Some("the writer stopped".into());
                        out.push(StoreEvent::Failed("the writer stopped".into()));
                    }
                    break;
                }
            }
        }
        out
    }
}

/// The budget ledger kept in a database's meta table, if any.
pub fn read_budget(path: &Path) -> Option<SavedLedger> {
    let db = Connection::open_with_flags(path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY).ok()?;
    let s: String = db.query_row("SELECT value FROM meta WHERE key = 'budget_ledger'", [], |r| r.get(0)).ok()?;
    serde_json::from_str(&s).ok()
}

/// What a replay found.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct ReplayReport {
    pub inputs: u64,
    pub checkpoints: u64,
    pub matched: u64,
    /// (transaction, expected, replayed) for each mismatch.
    pub mismatches: Vec<(u64, String, String)>,
    pub proposals: u64,
    /// Provider calls made by the replay (always zero: there is none).
    pub provider_calls: u64,
    pub final_hash: String,
    pub trades: u32,
    pub ticks: u64,
}

/// A session recording, loaded for replay.
pub struct Recording {
    pub initial: Sim,
    pub txs: Vec<(u64, u64, Input)>,
    /// Transcript checkpoints by transaction ("t:..."), and full-state ones
    /// ("s:...") by transaction.
    pub checkpoints: std::collections::BTreeMap<u64, String>,
    pub state_checkpoints: std::collections::BTreeMap<u64, String>,
}

pub fn read_recording(path: &Path) -> Result<Recording, String> {
    let db = Connection::open_with_flags(path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY).map_err(sql_err)?;
    let schema: Option<String> = db.query_row("SELECT value FROM meta WHERE key = 'session_schema'", [], |r| r.get(0)).optional().map_err(|e| format!("not a session recording: {e}"))?;
    if schema.as_deref() != Some(SESSION_SCHEMA.to_string().as_str()) {
        return Err(format!("unsupported recording version {schema:?} (this build reads {SESSION_SCHEMA})"));
    }
    let record: Option<String> = db.query_row("SELECT value FROM meta WHERE key = 'record_schema'", [], |r| r.get(0)).optional().map_err(sql_err)?;
    if record.as_deref() != Some(SCHEMA_VERSION.to_string().as_str()) {
        return Err(format!("recorded with record schema {}; this build replays schema {SCHEMA_VERSION} only (record it again with this build)", record.as_deref().unwrap_or("?")));
    }
    let state: String = db.query_row("SELECT state FROM initial WHERE id = 1", [], |r| r.get(0)).map_err(|e| format!("no initial state: {e}"))?;
    let initial: Sim = serde_json::from_str(&state).map_err(|e| format!("corrupt initial state: {e}"))?;
    let mut st = db.prepare("SELECT n, tick, input FROM tx ORDER BY n").map_err(sql_err)?;
    let rows = st.query_map([], |r| Ok((r.get::<_, i64>(0)? as u64, r.get::<_, i64>(1)? as u64, r.get::<_, String>(2)?))).map_err(sql_err)?;
    let mut txs = Vec::new();
    for r in rows {
        let (n, tick, input) = r.map_err(sql_err)?;
        txs.push((n, tick, serde_json::from_str(&input).map_err(|e| format!("corrupt input {n}: {e}"))?));
    }
    let mut st = db.prepare("SELECT n, hash FROM checkpoints").map_err(sql_err)?;
    let rows: Vec<(i64, String)> = st.query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?))).map_err(sql_err)?.collect::<Result<_, _>>().map_err(sql_err)?;
    let mut checkpoints = std::collections::BTreeMap::new();
    let mut state_checkpoints = std::collections::BTreeMap::new();
    for (n, h) in rows {
        if let Some(x) = h.strip_prefix("s:") {
            state_checkpoints.insert((-n - 1) as u64, x.to_string());
        } else if let Some(x) = h.strip_prefix("t:") {
            checkpoints.insert(n as u64, x.to_string());
        } else {
            // Recordings from before transcript checkpoints: full-state hashes.
            state_checkpoints.insert(n as u64, h);
        }
    }
    Ok(Recording { initial, txs, checkpoints, state_checkpoints })
}

/// Run a recording back through the reducer: the same inputs in the same
/// order, recorded reasoning results instead of any provider, state hashes
/// compared at every checkpoint.
pub fn replay(rec: &Recording) -> (Sim, ReplayReport) {
    let mut sim = rec.initial.clone();
    let mut report = ReplayReport::default();
    let mut transcript = 0u64;
    let check = |report: &mut ReplayReport, n: u64, expected: &String, got: String| {
        report.checkpoints += 1;
        if *expected == got {
            report.matched += 1;
        } else {
            report.mismatches.push((n, expected.clone(), got));
        }
    };
    if let Some(expected) = rec.state_checkpoints.get(&0) {
        check(&mut report, 0, expected, format!("{:016x}", sim.state_hash()));
    }
    for (n, tick, input) in &rec.txs {
        if sim.tick != *tick {
            report.mismatches.push((*n, format!("applied after step {tick}"), format!("replay at step {}", sim.tick)));
        }
        if matches!(input, Input::Proposal(_)) {
            report.proposals += 1;
        }
        let applied = sim.apply(input.clone());
        transcript = roll(transcript, input, &applied.changes);
        report.inputs += 1;
        if let Some(expected) = rec.checkpoints.get(n) {
            check(&mut report, *n, expected, format!("{transcript:016x}"));
        }
        if let Some(expected) = rec.state_checkpoints.get(n) {
            check(&mut report, *n, expected, format!("{:016x}", sim.state_hash()));
        }
    }
    report.final_hash = format!("{:016x}", sim.state_hash());
    report.trades = sim.trade.completed;
    report.ticks = sim.tick;
    (sim, report)
}
