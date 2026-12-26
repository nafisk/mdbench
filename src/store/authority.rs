//! Write a new private marker first, commit its identity to SQLite, then
//! publish it. Only a matching committed generation can finish publication.
use super::*;
use rusqlite::Transaction;
use std::{
    io::{Read, Write},
    path::PathBuf,
};

fn location(db: &Connection) -> Result<&Path> {
    Path::new(db.path().ok_or(Error::UnsafeLocation)?)
        .parent()
        .ok_or(Error::UnsafeLocation)
}

fn marker(db: &Connection, file: &fs::File, nonce: &[u8], legacy: bool) -> Result<String> {
    let data = fs::symlink_metadata(location(db)?.join("history.db"))?;
    let stamp = file.metadata()?;
    validate(&data, false)?;
    validate(&stamp, false)?;
    let mut fields = vec![
        Digest::text(if legacy {
            "authority/v1"
        } else {
            "authority/v2"
        }),
        Digest::bytes(nonce),
        Digest::integer(data.dev().into()),
        Digest::integer(data.ino().into()),
        Digest::integer(stamp.dev().into()),
        Digest::integer(stamp.ino().into()),
    ];
    if legacy {
        fields.extend([
            Digest::integer(stamp.ctime().into()),
            Digest::integer(stamp.ctime_nsec().into()),
        ]);
    } else if let Ok(created) = stamp.created() {
        let at = created
            .duration_since(std::time::UNIX_EPOCH)
            .map_err(|_| Error::Corrupt)?;
        fields.push(Digest::integer(at.as_nanos() as i128));
    }
    Ok(Digest::list(&fields).to_string())
}

fn matches(db: &Connection, path: &Path, expected: &str, legacy: bool) -> Result<bool> {
    let file = match fs::OpenOptions::new()
        .read(true)
        .custom_flags((rustix::fs::OFlags::NOFOLLOW | rustix::fs::OFlags::NONBLOCK).bits() as i32)
        .open(path)
    {
        Ok(file) => file,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(false),
        Err(_) => return Err(Error::UnsafeLocation),
    };
    let mut bytes = Vec::new();
    (&file).take(33).read_to_end(&mut bytes)?;
    Ok(bytes.len() == 32 && marker(db, &file, &bytes, legacy)? == expected)
}

pub(super) struct Publication {
    dir: PathBuf,
    temp: PathBuf,
}
impl Publication {
    fn new(dir: &Path, nonce: ActivityId) -> Self {
        Self {
            dir: dir.to_owned(),
            temp: dir.join(format!(".generation-{nonce}")),
        }
    }
    fn publish(&self) -> Result<()> {
        fs::rename(&self.temp, self.dir.join("history.authority"))?;
        fs::File::open(&self.dir)?.sync_all()?;
        Ok(())
    }
}

// SQLite releases its writer lock at commit. Keep the rename ordered with
// the next writer's validation even if another process has already begun.
fn publication_lock(tx: &Transaction<'_>) -> Result<fs::File> {
    let file = fs::OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .mode(0o600)
        .custom_flags((rustix::fs::OFlags::NOFOLLOW | rustix::fs::OFlags::NONBLOCK).bits() as i32)
        .open(location(tx)?.join("publication.lock"))
        .map_err(|_| Error::UnsafeLocation)?;
    validate(&file.metadata()?, false)?;
    file.lock()?;
    Ok(file)
}

// Called under BEGIN IMMEDIATE. The previous writer may have committed
// while its marker was still staged, including a kill before the rename.
pub(super) fn current(tx: &Transaction<'_>, version: i32) -> Result<bool> {
    if version < 15 {
        return Ok(true);
    }
    let _lock = publication_lock(tx)?;
    let dir = location(tx)?;
    let path = dir.join("history.authority");
    let generation: String = tx.query_row(
        "SELECT generation FROM authority_generation WHERE singleton=1",
        [],
        |r| r.get(0),
    )?;
    if version < 18 {
        return matches(tx, &path, &generation, true);
    }
    if matches(tx, &path, &generation, false)? {
        return Ok(true);
    }
    let nonce: String = tx.query_row(
        "SELECT nonce FROM authority_generation WHERE singleton=1",
        [],
        |r| r.get(0),
    )?;
    let file = Publication::new(dir, nonce.parse().map_err(|_| Error::Corrupt)?);
    if matches(tx, &file.temp, &generation, false)? {
        file.publish()?;
    }
    matches(tx, &path, &generation, false)
}

pub(super) fn stage(tx: &Transaction<'_>) -> Result<Publication> {
    let nonce = ActivityId::new()?;
    let file = Publication::new(location(tx)?, nonce);
    let out = fs::OpenOptions::new()
        .create_new(true)
        .write(true)
        .mode(0o600)
        .open(&file.temp)?;
    let prepare = || -> Result<()> {
        let bytes = nonce.to_string();
        (&out).write_all(bytes.as_bytes())?;
        out.sync_all()?;
        fs::File::open(&file.dir)?.sync_all()?;
        let digest = marker(tx, &out, bytes.as_bytes(), false)?;
        if tx.execute(
            "UPDATE authority_generation SET generation=?1,nonce=?2 WHERE singleton=1",
            params![digest, bytes],
        )? != 1
        {
            return Err(Error::Corrupt);
        }
        Ok(())
    };
    if let Err(e) = prepare() {
        let _ = fs::remove_file(&file.temp);
        return Err(e);
    }
    Ok(file)
}

pub(crate) fn commit_authority(tx: Transaction<'_>) -> Result<()> {
    let _lock = publication_lock(&tx)?;
    let staged = stage(&tx)?;
    tx.commit()?;
    staged.publish()
}

// Only new work is subject to backpressure. Completion, Stop and revocation
// must still make progress when readers are holding old snapshots.
pub(super) fn checkpoint(db: &Connection) -> Result<()> {
    const CAP: u64 = 8 * 1024 * 1024;
    let wal = location(db)?.join("history.db-wal");
    let metadata = match fs::symlink_metadata(wal) {
        Ok(metadata) => metadata,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(_) => return Err(Error::Io),
    };
    validate(&metadata, false)?;
    if metadata.len() >= CAP {
        let (busy, frames, copied): (i64, i64, i64) =
            db.query_row("PRAGMA wal_checkpoint(PASSIVE)", [], |r| {
                Ok((r.get(0)?, r.get(1)?, r.get(2)?))
            })?;
        let page: i64 = db.query_row("PRAGMA page_size", [], |r| r.get(0))?;
        if busy != 0 || (frames - copied).saturating_mul(page + 24) >= CAP as i64 {
            return Err(Error::Busy);
        }
    }
    Ok(())
}
