//! An in-place restore preserves the database inode. Keep a generation
//! outside SQLite and advance it before committing authority changes.
//! A crash between file replacement and commit leaves history read-only.
use super::*;
use rusqlite::Transaction;
use std::io::{Read, Write};

fn location(db: &Connection) -> Result<&Path> {
    Path::new(db.path().ok_or(Error::UnsafeLocation)?)
        .parent()
        .ok_or(Error::UnsafeLocation)
}

// Restoring the bytes of both files cannot restore the external file's
// change-time and identity. A filesystem-level rollback of the whole host
// still needs an independent authority before enabling billable work.
fn marker(db: &Connection, file: &fs::File, nonce: &[u8]) -> Result<String> {
    let data = fs::symlink_metadata(location(db)?.join("history.db"))?;
    let stamp = file.metadata()?;
    validate(&data, false)?;
    validate(&stamp, false)?;
    Ok(Digest::list(&[
        Digest::text("authority/v1"),
        Digest::bytes(nonce),
        Digest::integer(data.dev().into()),
        Digest::integer(data.ino().into()),
        Digest::integer(stamp.dev().into()),
        Digest::integer(stamp.ino().into()),
        Digest::integer(stamp.ctime().into()),
        Digest::integer(stamp.ctime_nsec().into()),
    ])
    .to_string())
}

pub(super) fn matches(db: &Connection) -> Result<bool> {
    let path = location(db)?.join("history.authority");
    let file = match fs::OpenOptions::new()
        .read(true)
        .custom_flags((rustix::fs::OFlags::NOFOLLOW | rustix::fs::OFlags::NONBLOCK).bits() as i32)
        .open(path)
    {
        Ok(file) => file,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(false),
        Err(_) => return Err(Error::UnsafeLocation),
    };
    validate(&file.metadata()?, false)?;
    let mut saved = Vec::new();
    (&file).take(128).read_to_end(&mut saved)?;
    let generation: String = db.query_row(
        "SELECT generation FROM authority_generation WHERE singleton=1",
        [],
        |r| r.get(0),
    )?;
    Ok(saved.len() == 32 && marker(db, &file, &saved)? == generation)
}

pub(crate) fn commit_authority(tx: Transaction<'_>) -> Result<()> {
    let dir = location(&tx)?;
    let nonce = ActivityId::new()?.to_string();
    let temp = dir.join(format!(".generation-{nonce}"));
    let mut file = fs::OpenOptions::new()
        .create_new(true)
        .write(true)
        .mode(0o600)
        .open(&temp)?;
    let mut replace = || -> Result<()> {
        file.write_all(nonce.as_bytes())?;
        file.sync_all()?;
        fs::rename(&temp, dir.join("history.authority"))?;
        fs::File::open(dir)?.sync_all()?;
        Ok(())
    };
    if let Err(error) = replace() {
        let _ = fs::remove_file(&temp);
        return Err(error);
    }
    let digest = marker(&tx, &file, nonce.as_bytes())?;
    if tx.execute(
        "UPDATE authority_generation SET generation=?1 WHERE singleton=1",
        [digest],
    )? != 1
    {
        return Err(Error::Corrupt);
    }
    tx.commit()?;
    Ok(())
}

// A long reader can pin the log even with autocheckpoint enabled.
// Bound admission between transactions until that reader releases its view.
pub(super) fn checkpoint(db: &Connection) -> Result<()> {
    let wal = location(db)?.join("history.db-wal");
    let metadata = match fs::symlink_metadata(wal) {
        Ok(metadata) => metadata,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(_) => return Err(Error::Io),
    };
    validate(&metadata, false)?;
    if metadata.len() >= 8 * 1024 * 1024 {
        let (busy, frames, copied): (i64, i64, i64) =
            db.query_row("PRAGMA wal_checkpoint(PASSIVE)", [], |r| {
                Ok((r.get(0)?, r.get(1)?, r.get(2)?))
            })?;
        if busy != 0 || copied < frames {
            return Err(Error::Busy);
        }
    }
    Ok(())
}
