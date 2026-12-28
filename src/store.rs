//! Private local storage. Admission and projection updates share a SQLite transaction.
mod authority;
use crate::{
    identity::{ActivityId, Digest},
    input::{self, FILE_LIMIT},
    metrics::Measurement,
    pack,
};
pub(crate) use authority::commit_authority;
use rusqlite::{Connection, OpenFlags, TransactionBehavior, params};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use std::{
    fs, io,
    os::unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt},
    path::Path,
    time::Duration,
};

const APPLICATION: i32 = 0x4d44424e;
const MIGRATIONS: &[&str] = &[
    include_str!("../migrations/001_initial.sql"),
    include_str!("../migrations/002_registry.sql"),
    include_str!("../migrations/003_plans.sql"),
    include_str!("../migrations/004_case_assets.sql"),
    include_str!("../migrations/005_attempts.sql"),
    include_str!("../migrations/006_artifacts.sql"),
    include_str!("../migrations/007_recorded.sql"),
    include_str!("../migrations/008_trial_bindings.sql"),
    include_str!("../migrations/009_grant_partitions.sql"),
    include_str!("../migrations/010_launch.sql"),
    include_str!("../migrations/011_occupancy.sql"),
    include_str!("../migrations/012_receipts.sql"),
    include_str!("../migrations/013_recovery.sql"),
    include_str!("../migrations/014_operations.sql"),
    include_str!("../migrations/015_authority.sql"),
    include_str!("../migrations/016_projections.sql"),
    include_str!("../migrations/017_findings.sql"),
    include_str!("../migrations/018_publication.sql"),
    include_str!("../migrations/019_grade_sets.sql"),
    include_str!("../migrations/020_provenance.sql"),
    include_str!("../migrations/021_schedule.sql"),
    include_str!("../migrations/022_authoring.sql"),
    include_str!("../migrations/023_validation.sql"),
    include_str!("../migrations/024_control_evidence.sql"),
    include_str!("../migrations/025_authored_selections.sql"),
    include_str!("../migrations/026_reports.sql"),
    include_str!("../migrations/027_discovery.sql"),
    include_str!("../migrations/028_authoring_model.sql"),
    include_str!("../migrations/029_skill_scores.sql"),
];
const SCHEMA: i32 = MIGRATIONS.len() as i32;
const MAX_RUN_BYTES: usize = 32 * FILE_LIMIT;

#[derive(Debug, PartialEq, Eq)]
pub enum Error {
    UnsafeLocation,
    Io,
    Database,
    StorageFull,
    Busy,
    Unsupported,
    Corrupt,
    TooLarge,
    UnsafeData,
    ReadOnly,
    Missing,
}

pub type Result<T> = std::result::Result<T, Error>;
impl From<io::Error> for Error {
    fn from(_: io::Error) -> Self {
        Self::Io
    }
}
impl From<rusqlite::Error> for Error {
    fn from(e: rusqlite::Error) -> Self {
        use rusqlite::ErrorCode::*;
        match e.sqlite_error_code() {
            Some(DiskFull) => Self::StorageFull,
            Some(DatabaseBusy | DatabaseLocked) => Self::Busy,
            Some(DatabaseCorrupt | NotADatabase) => Self::Corrupt,
            _ if matches!(e, rusqlite::Error::QueryReturnedNoRows) => Self::Missing,
            _ => Self::Database,
        }
    }
}

#[derive(Serialize, Deserialize, PartialEq, Eq, Debug)]
#[serde(deny_unknown_fields)]
pub struct Run {
    pub id: ActivityId,
    pub parent: Option<ActivityId>,
    pub started: i64,
    pub title: String,
    pub version: String,
    pub suite: Digest,
    pub skill: Option<Digest>,
    pub settings: Digest,
    pub trials: usize,
    pub simulated: bool,
}

#[derive(Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
struct Evidence {
    pub case: String,
    pub trial: usize,
    pub kind: String,
    pub content: Option<String>,
    pub omission: Option<String>,
}

#[derive(PartialEq, Eq)]
pub struct Record {
    pub run: Run,
    pub measurements: Vec<Measurement>,
    evidence: Vec<Evidence>,
}

impl Record {
    /// Only the original history format carried inline evidence. New artifacts are scoped.
    pub fn new(run: Run, measurements: Vec<Measurement>) -> Self {
        Self {
            run,
            measurements,
            evidence: Vec::new(),
        }
    }
}

pub struct Summary {
    pub imported: bool,
    pub number: i64,
    pub id: ActivityId,
    pub started: i64,
    pub title: String,
    pub trials: usize,
}

pub struct Store {
    pub(crate) writer: std::sync::Arc<std::sync::Mutex<()>>,
    pub(crate) db: Connection,
    read_only: bool,
}

fn private(path: &Path, directory: bool) -> Result<()> {
    validate(&fs::symlink_metadata(path)?, directory)
}

fn validate(metadata: &fs::Metadata, directory: bool) -> Result<()> {
    let regular = if directory {
        metadata.is_dir()
    } else {
        metadata.is_file() && metadata.nlink() == 1
    };
    if !regular
        || metadata.uid() != rustix::process::geteuid().as_raw()
        || metadata.mode() & 0o077 != 0
    {
        return Err(Error::UnsafeLocation);
    }
    Ok(())
}

fn check_files(dir: &Path) -> Result<()> {
    for name in [
        "history.db",
        "history.db-wal",
        "history.db-shm",
        "history.db-journal",
        "history.authority",
    ] {
        let path = dir.join(name);
        match fs::symlink_metadata(&path) {
            Ok(metadata) => validate(&metadata, false)?,
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            Err(_) => return Err(Error::Io),
        }
    }
    Ok(())
}

impl Store {
    /// The caller chooses an absolute, physical per-user directory, outside the evaluated tree.
    pub fn open(dir: &Path) -> Result<Self> {
        let parent = dir.parent().ok_or(Error::UnsafeLocation)?;
        if !dir.is_absolute() || parent.canonicalize()? != parent || dir.file_name().is_none() {
            return Err(Error::UnsafeLocation);
        }
        match fs::DirBuilder::new().mode(0o700).create(dir) {
            Ok(()) => {}
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {}
            Err(_) => return Err(Error::Io),
        }
        private(dir, true)?;
        let directory = fs::File::open(dir)?;
        directory.lock()?;
        check_files(dir)?;
        let path = dir.join("history.db");
        match fs::OpenOptions::new()
            .create_new(true)
            .write(true)
            .mode(0o600)
            .open(&path)
        {
            Ok(_) => {}
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {}
            Err(_) => return Err(Error::Io),
        }
        private(&path, false)?;
        let flags = OpenFlags::SQLITE_OPEN_NOFOLLOW | OpenFlags::SQLITE_OPEN_PRIVATE_CACHE;
        let mut db = Connection::open_with_flags(&path, flags | OpenFlags::SQLITE_OPEN_READ_WRITE)?;
        configure(&db)?;
        let (application, version) = versions(&db)?;
        let recovery = || -> Result<Self> {
            let db = Connection::open_with_flags(&path, flags | OpenFlags::SQLITE_OPEN_READ_ONLY)?;
            configure(&db)?;
            db.execute_batch("PRAGMA query_only=ON;")?;
            Ok(Self {
                db,
                read_only: true,
                writer: Default::default(),
            })
        };
        if version > SCHEMA && application == APPLICATION {
            return recovery();
        }
        if (application, version) != (0, 0) && (application != APPLICATION || version < 1) {
            return Err(Error::Unsupported);
        }
        if rusqlite::version_number() < 3_037_000 {
            return Err(Error::Unsupported);
        }
        match integrity(&db) {
            Ok(()) => {}
            Err(Error::Corrupt) => return recovery(),
            Err(e) => return Err(e),
        }
        if version >= 15 {
            let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
            let valid = authority::current(&tx, version);
            drop(tx);
            match valid {
                Ok(true) => {}
                Ok(false) | Err(Error::Missing | Error::Corrupt) => return recovery(),
                Err(e) => return Err(e),
            }
        } else if dir.join("history.authority").try_exists()? {
            return recovery();
        }
        let failed = dir.join(format!("failed-v{version}-to-v{SCHEMA}"));
        if version > 0 && version < SCHEMA {
            if failed.try_exists()? {
                return recovery();
            }
            backup(&db, dir, version)?;
        }
        if version < SCHEMA {
            let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
            let (owner, current) = versions(&tx)?;
            if current == 0 {
                let objects: i64 =
                    tx.query_row("SELECT count(*) FROM sqlite_schema", [], |r| r.get(0))?;
                if owner != 0 || objects != 0 {
                    return Err(Error::Unsupported);
                }
                tx.pragma_update(None, "application_id", APPLICATION)?;
            } else if owner != APPLICATION || !(1..=SCHEMA).contains(&current) {
                return Err(Error::Unsupported);
            }
            let _old_locks = if (13..15).contains(&current) {
                match crate::run::recovery::migration_locks(&tx) {
                    Ok(locks) => locks,
                    Err(_) => {
                        drop(tx);
                        return recovery();
                    }
                }
            } else {
                Vec::new()
            };
            for migration in &MIGRATIONS[current as usize..] {
                if let Err(e) = tx.execute_batch(migration) {
                    if current > 0 {
                        drop(tx);
                        // A known failed migration must not write another backup
                        // every time a reader opens the same version.
                        fs::OpenOptions::new()
                            .write(true)
                            .mode(0o600)
                            .create_new(true)
                            .open(&failed)?;
                        return recovery();
                    }
                    return Err(e.into());
                }
            }
            tx.pragma_update(None, "user_version", SCHEMA)?;
            integrity(&tx)?;
            commit_authority(tx)?;
        }
        let mode: String = db.query_row("PRAGMA journal_mode=WAL", [], |r| r.get(0))?;
        if mode != "wal" {
            return Err(Error::Unsupported);
        }
        db.execute_batch("PRAGMA synchronous=FULL; PRAGMA wal_autocheckpoint=256; PRAGMA journal_size_limit=4194304;")?;
        check_files(dir)?;
        Ok(Self {
            db,
            read_only: false,
            writer: Default::default(),
        })
    }

    pub(crate) fn schema(&self) -> Result<i32> {
        versions(&self.db).map(|(_, version)| version)
    }

    pub fn read_only(&self) -> bool {
        self.read_only
    }

    // Shared borrowing lets read-side invariants run on the same locked connection.
    // SQLite rejects nesting. Dropping the transaction rolls back on any error.
    pub(crate) fn immediate(&self) -> Result<rusqlite::Transaction<'_>> {
        if self.read_only {
            return Err(Error::ReadOnly);
        }
        // Only one worker should contend for SQLite's writer lock at once. Otherwise
        // repeated grants can starve a sibling in SQLite's increasing busy backoff.
        let waiting = self.writer.lock().map_err(|_| Error::Busy)?;
        let tx = rusqlite::Transaction::new_unchecked(&self.db, TransactionBehavior::Immediate)?;
        drop(waiting);
        if !authority::current(&tx, versions(&tx)?.1)? {
            return Err(Error::ReadOnly);
        }
        Ok(tx)
    }
    pub(crate) fn admission(&self) -> Result<rusqlite::Transaction<'_>> {
        if self.read_only {
            return Err(Error::ReadOnly);
        }
        authority::checkpoint(&self.db)?;
        self.immediate()
    }

    pub(crate) fn write(&mut self) -> Result<rusqlite::Transaction<'_>> {
        self.immediate()
    }
}

fn integrity(db: &Connection) -> Result<()> {
    let status: String = db.query_row("PRAGMA quick_check(1)", [], |r| r.get(0))?;
    if status != "ok" || db.prepare("PRAGMA foreign_key_check")?.exists([])? {
        return Err(Error::Corrupt);
    }
    Ok(())
}

fn backup(db: &Connection, dir: &Path, version: i32) -> Result<()> {
    let path = dir.join(format!("before-v{version}-{}.db", ActivityId::new()?));
    fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&path)?;
    {
        use rusqlite::backup::{Backup, StepResult};
        let mut target = Connection::open_with_flags(
            &path,
            OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_NOFOLLOW,
        )?;
        let copy = Backup::new(db, &mut target)?;
        if !matches!(copy.step(-1)?, StepResult::Done) {
            return Err(Error::Busy);
        }
        drop(copy);
        // Make the verified backup a standalone file, including for WAL sources.
        let mode: String = target.query_row("PRAGMA journal_mode=DELETE", [], |r| r.get(0))?;
        if mode != "delete" {
            return Err(Error::Corrupt);
        }
    }
    private(&path, false)?;
    let saved = Connection::open_with_flags(
        path,
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NOFOLLOW,
    )?;
    if versions(&saved)? != (APPLICATION, version) {
        return Err(Error::Corrupt);
    }
    integrity(&saved)
}

fn configure(db: &Connection) -> Result<()> {
    db.busy_timeout(Duration::from_secs(5))?;
    db.execute_batch(
        "PRAGMA trusted_schema=OFF; PRAGMA foreign_keys=ON; PRAGMA temp_store=MEMORY;",
    )?;
    Ok(())
}
fn versions(db: &Connection) -> Result<(i32, i32)> {
    Ok((
        db.query_row("PRAGMA application_id", [], |r| r.get(0))?,
        db.query_row("PRAGMA user_version", [], |r| r.get(0))?,
    ))
}

pub(crate) fn digest(value: &impl Serialize) -> Result<Digest> {
    Ok(Digest::document(encode(value)?.as_bytes()))
}

pub(crate) fn encode(value: &impl Serialize) -> Result<String> {
    pack::checked_value(value).map_err(|_| Error::UnsafeData)?;
    let text = serde_json::to_string(value).map_err(|_| Error::UnsafeData)?;
    if text.len() > FILE_LIMIT {
        return Err(Error::TooLarge);
    }
    input::check_text(&text).map_err(|_| Error::UnsafeData)?;
    Ok(text)
}

pub(crate) fn decode<T: DeserializeOwned + Serialize>(text: &str) -> Result<T> {
    if text.len() > FILE_LIMIT {
        return Err(Error::TooLarge);
    }
    let data = serde_json::from_str(text).map_err(|_| Error::Corrupt)?;
    pack::checked_value(&data).map_err(|_| Error::Corrupt)?;
    Ok(data)
}

fn bodies(values: &[impl Serialize], remaining: &mut usize) -> Result<Vec<String>> {
    values
        .iter()
        .map(|value| {
            let text = encode(value)?;
            *remaining = remaining.checked_sub(text.len()).ok_or(Error::TooLarge)?;
            Ok(text)
        })
        .collect()
}

fn group_digest(values: &[String]) -> Digest {
    Digest::list(
        &values
            .iter()
            .map(|s| Digest::bytes(s.as_bytes()))
            .collect::<Vec<_>>(),
    )
}

fn insert_children(db: &Connection, id: &str, items: &[String], sql: &str) -> Result<()> {
    let mut insert = db.prepare(sql)?;
    for (ordinal, text) in items.iter().enumerate() {
        insert.execute(params![
            id,
            i64::try_from(ordinal).map_err(|_| Error::TooLarge)?,
            text,
            Digest::bytes(text.as_bytes()).to_string()
        ])?;
    }
    Ok(())
}

fn read_children<T: DeserializeOwned + Serialize>(
    db: &Connection,
    id: &str,
    remaining: &mut usize,
    sql: &str,
) -> Result<(Vec<T>, Digest)> {
    let mut statement = db.prepare(sql)?;
    let mut rows = statement.query([id])?;
    let mut values = Vec::new();
    let mut digests = Vec::new();
    while let Some(row) = rows.next()? {
        let index = usize::try_from(row.get::<_, i64>(0)?).map_err(|_| Error::Corrupt)?;
        let text: String = row.get(1)?;
        *remaining = remaining.checked_sub(text.len()).ok_or(Error::TooLarge)?;
        let digest = Digest::bytes(text.as_bytes());
        if index != values.len() || row.get::<_, String>(2)? != digest.to_string() {
            return Err(Error::Corrupt);
        }
        digests.push(digest);
        values.push(decode(&text)?);
    }
    Ok((values, Digest::list(&digests)))
}

impl Store {
    pub(crate) fn read_snapshot(&self) -> rusqlite::Result<Option<rusqlite::Transaction<'_>>> {
        self.db
            .is_autocommit()
            .then(|| self.db.unchecked_transaction())
            .transpose()
    }

    pub fn save(&mut self, record: &Record) -> Result<i64> {
        let tx = self.admission()?;
        let number = Self::insert_record(&tx, record)?;
        tx.commit()?;
        Ok(number)
    }

    pub(crate) fn insert_record(tx: &rusqlite::Transaction<'_>, record: &Record) -> Result<i64> {
        let run = &record.run;
        if run.trials == 0
            || run.title.trim().is_empty()
            || record.evidence.iter().any(|e| {
                e.trial == 0
                    || e.trial > run.trials
                    || e.case.trim().is_empty()
                    || e.kind.trim().is_empty()
                    || (e.content.is_none()
                        && e.omission.as_deref().is_none_or(|s| s.trim().is_empty()))
            })
        {
            return Err(Error::UnsafeData);
        }
        // Validate every record before the first write, including to a rollback journal.
        let text = encode(run)?;
        let mut remaining = MAX_RUN_BYTES - text.len();
        let measurements = bodies(&record.measurements, &mut remaining)?;
        let evidence = bodies(&record.evidence, &mut remaining)?;
        let digest = Digest::list(&[
            Digest::bytes(text.as_bytes()),
            group_digest(&measurements),
            group_digest(&evidence),
        ]);
        let id = run.id.to_string();
        tx.execute(
            "INSERT INTO runs(id,version,record,digest) VALUES(?1,1,?2,?3)",
            params![id, text, digest.to_string()],
        )?;
        insert_children(
            tx,
            &id,
            &measurements,
            "INSERT INTO measurements VALUES(?1,?2,?3,?4)",
        )?;
        insert_children(
            tx,
            &id,
            &evidence,
            "INSERT INTO evidence VALUES(?1,?2,?3,?4)",
        )?;
        tx.execute(
            if versions(tx)?.1>=26{
            "INSERT INTO history(number,run_id,started,title,trials) SELECT number,?1,?2,?3,?4 FROM next_history_number"
            }else{
            "INSERT INTO history(run_id,started,title,trials) VALUES(?1,?2,?3,?4)"
            },
            params![
                id,
                run.started,
                run.title,
                i64::try_from(run.trials).map_err(|_| Error::TooLarge)?
            ],
        )?;
        Ok(tx.last_insert_rowid())
    }

    pub fn get(&self, id: ActivityId) -> Result<Record> {
        let key = id.to_string();
        let _snapshot = self.read_snapshot()?;
        let (version, text, digest): (i32, String, String) = self.db.query_row(
            "SELECT version,record,digest FROM runs WHERE id=?1",
            [&key],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )?;
        if version != 1 {
            return Err(Error::Unsupported);
        }
        let run: Run = decode(&text)?;
        let mut remaining = MAX_RUN_BYTES - text.len();
        let (measurements, metrics_digest) = read_children(
            &self.db,
            &key,
            &mut remaining,
            "SELECT ordinal,record,digest FROM measurements WHERE run_id=?1 ORDER BY ordinal",
        )?;
        let (evidence, evidence_digest) = read_children(
            &self.db,
            &key,
            &mut remaining,
            "SELECT ordinal,record,digest FROM evidence WHERE run_id=?1 ORDER BY ordinal",
        )?;
        let actual = Digest::list(&[
            Digest::bytes(text.as_bytes()),
            metrics_digest,
            evidence_digest,
        ]);
        if actual.to_string() != digest || run.id != id {
            return Err(Error::Corrupt);
        }
        Ok(Record {
            run,
            measurements,
            evidence,
        })
    }

    /// A broken row does not hide the rest of the local history.
    pub fn history(&self) -> Result<Vec<Result<Summary>>> {
        let mut stmt=self.db.prepare(if self.schema()? >=26 {
        "SELECT number,run_id,started,title,trials,imported FROM all_history ORDER BY started DESC,number DESC"
        }else{"SELECT number,run_id,started,title,trials,0 FROM history ORDER BY started DESC,number DESC"})?;
        let mut rows = stmt.query([])?;
        let mut history = Vec::new();
        while let Some(row) = rows.next()? {
            let summary = || {
                let key: String = row.get(1)?;
                let id = key.parse().map_err(|_| Error::Corrupt)?;
                let title: String = row.get(3)?;
                input::check_text(&title).map_err(|_| Error::Corrupt)?;
                Ok(Summary {
                    imported: row.get(5)?,
                    number: row.get(0)?,
                    id,
                    started: row.get(2)?,
                    title,
                    trials: usize::try_from(row.get::<_, i64>(4)?).map_err(|_| Error::Corrupt)?,
                })
            };
            history.push(summary());
        }
        Ok(history)
    }
}

#[cfg(test)]
mod tests;
