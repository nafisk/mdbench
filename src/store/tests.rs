use super::*;
use crate::metrics::{Coverage, Fraction, Measure, Observation};
use std::{
    os::unix::fs::{PermissionsExt, symlink},
    path::PathBuf,
    process::Command,
};

struct Home(PathBuf);
impl Home {
    fn new() -> Self {
        Self(
            std::env::temp_dir()
                .canonicalize()
                .unwrap()
                .join(format!("mdbench-{}", ActivityId::new().unwrap())),
        )
    }
    fn open(&self) -> Store {
        Store::open(&self.0).unwrap()
    }
}
impl Drop for Home {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn typed_documents_and_pack_values_retain_their_distinct_pins() {
    #[derive(Serialize)]
    struct Fields {
        z: u8,
        a: u8,
    }
    let fields = Fields { z: 1, a: 2 };
    assert_eq!(encode(&fields).unwrap(), r#"{"z":1,"a":2}"#);
    assert_eq!(
        digest(&fields).unwrap().to_string(),
        "c5c2b1fdd0d4a83cda3ff79c9c74f2c72e2a92920afda20bcafc90c1a72f86a9"
    );
    assert_eq!(
        pack::screened(&fields).unwrap().to_string(),
        "08d7a8f8c1da8cadbd874ea77f431144cbb186aeffe4d9f5f9a5f34b2c63a968"
    );
}

fn record() -> Record {
    Record {
        run: Run {
            id: ActivityId::new().unwrap(),
            parent: None,
            started: 42,
            title: "synthetic".into(),
            version: env!("CARGO_PKG_VERSION").into(),
            suite: Digest::text("fixture"),
            skill: None,
            settings: Digest::text("simulation"),
            trials: 2,
            simulated: true,
        },
        measurements: vec![Measurement {
            measure: Measure {
                name: "elapsed".into(),
                unit: Some("ms".into()),
                rule: None,
            },
            observation: Observation::Value(Fraction::new(17, 2).unwrap()),
            sample_count: Some(100),
            coverage: Coverage::new(1, 2),
        }],
        evidence: vec![Evidence {
            case: "restore".into(),
            trial: 1,
            kind: "recorded excerpt".into(),
            content: Some("preserved".into()),
            omission: Some("private input withheld".into()),
        }],
    }
}

#[test]
fn private_wal_preserves_exact_values_and_hides_failed_transactions() {
    let home = Home::new();
    let mut store = home.open();
    let good = record();
    let failed = record();
    let n = store.save(&good).unwrap();
    assert_eq!(
        store
            .db
            .query_row("PRAGMA journal_mode", [], |r| r.get::<_, String>(0))
            .unwrap(),
        "wal"
    );
    assert_eq!(
        store
            .db
            .query_row("PRAGMA temp_store", [], |r| r.get::<_, i32>(0))
            .unwrap(),
        2
    );
    assert_eq!(fs::metadata(&home.0).unwrap().mode() & 0o777, 0o700);
    for file in ["history.db", "history.db-wal", "history.db-shm"] {
        assert_eq!(
            fs::metadata(home.0.join(file)).unwrap().mode() & 0o777,
            0o600
        );
    }
    store.db.execute_batch("CREATE TEMP TRIGGER fail_projection BEFORE INSERT ON history BEGIN SELECT RAISE(ABORT,'injected'); END;").unwrap();
    assert!(store.save(&failed).is_err());
    drop(store);
    let store = home.open();
    assert!(store.get(good.run.id).unwrap() == good);
    assert!(matches!(store.get(failed.run.id), Err(Error::Missing)));
    for table in ["history", "runs", "measurements", "evidence"] {
        assert_eq!(
            store
                .db
                .query_row(&format!("SELECT count(*) FROM {table}"), [], |r| r
                    .get::<_, i64>(0))
                .unwrap(),
            1
        );
    }
    let history = store.history().unwrap();
    assert_eq!(history.len(), 1);
    assert_eq!(history[0].as_ref().unwrap().number, n);
}

#[test]
fn unsafe_data_never_reaches_the_database_or_wal() {
    let home = Home::new();
    let mut store = home.open();
    let mut bad = record();
    let marker = "synthetic-rejected-marker";
    bad.evidence[0].content = Some(format!("API_KEY={marker}"));
    assert_eq!(store.save(&bad), Err(Error::UnsafeData));
    bad.evidence[0].content = Some("x".repeat(FILE_LIMIT + 1));
    assert_eq!(store.save(&bad), Err(Error::TooLarge));
    assert!(store.history().unwrap().is_empty());
    for file in fs::read_dir(&home.0).unwrap() {
        let data = fs::read(file.unwrap().path()).unwrap();
        assert!(!data.windows(marker.len()).any(|s| s == marker.as_bytes()));
    }
}

#[test]
fn corrupted_or_unsupported_runs_do_not_hide_healthy_history() {
    let home = Home::new();
    let mut store = home.open();
    let records = [record(), record(), record()];
    for item in &records {
        store.save(item).unwrap();
    }
    store
        .db
        .execute(
            "DELETE FROM evidence WHERE run_id=?1",
            [records[0].run.id.to_string()],
        )
        .unwrap();
    store
        .db
        .execute(
            "UPDATE runs SET version=2 WHERE id=?1",
            [records[1].run.id.to_string()],
        )
        .unwrap();
    assert!(matches!(store.get(records[0].run.id), Err(Error::Corrupt)));
    assert!(matches!(
        store.get(records[1].run.id),
        Err(Error::Unsupported)
    ));
    assert!(store.get(records[2].run.id).unwrap() == records[2]);
    assert_eq!(
        store.history().unwrap()[0].as_ref().unwrap().id,
        records[2].run.id
    );
}

#[test]
fn future_schema_is_read_only() {
    let home = Home::new();
    let mut db = home.open();
    let r = record();
    db.save(&r).unwrap();
    db.db
        .pragma_update(None, "user_version", SCHEMA + 1)
        .unwrap();
    drop(db);
    let mut reopened = home.open();
    assert!(reopened.read_only());
    assert_eq!(reopened.save(&record()), Err(Error::ReadOnly));
    assert!(reopened.get(r.run.id).unwrap() == r);
}

#[test]
fn refuse_nonprivate_storage_and_symlinked_sidecars() {
    let home = Home::new();
    fs::create_dir(&home.0).unwrap();
    fs::set_permissions(&home.0, fs::Permissions::from_mode(0o755)).unwrap();
    assert!(matches!(Store::open(&home.0), Err(Error::UnsafeLocation)));
    fs::set_permissions(&home.0, fs::Permissions::from_mode(0o700)).unwrap();
    for name in [
        "history.db",
        "history.db-wal",
        "history.db-shm",
        "history.db-journal",
    ] {
        let path = home.0.join(name);
        symlink("dangling", &path).unwrap();
        assert!(matches!(Store::open(&home.0), Err(Error::UnsafeLocation)));
        fs::remove_file(path).unwrap();
    }
}

#[test]
fn a_reader_keeps_its_snapshot_while_a_second_process_commits() {
    const CHILD: &str = "MDBENCH_SYNTHETIC_CHILD_HOME";
    if let Some(dir) = std::env::var_os(CHILD) {
        Store::open(Path::new(&dir))
            .unwrap()
            .save(&record())
            .unwrap();
        return;
    }
    let home = Home::new();
    let store = home.open();
    store.db.execute_batch("BEGIN DEFERRED").unwrap();
    assert!(store.history().unwrap().is_empty());
    let child = Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "store::tests::a_reader_keeps_its_snapshot_while_a_second_process_commits",
        ])
        .env(CHILD, &home.0)
        .output()
        .unwrap();
    assert!(
        child.status.success(),
        "{}",
        String::from_utf8_lossy(&child.stdout)
    );
    assert!(store.history().unwrap().is_empty());
    store.db.execute_batch("COMMIT").unwrap();
    assert_eq!(store.history().unwrap().len(), 1);
}

#[test]
fn migrating_v1_preserves_history_and_verifies_a_private_backup() {
    let home = Home::new();
    fs::DirBuilder::new().mode(0o700).create(&home.0).unwrap();
    let path = home.0.join("history.db");
    fs::OpenOptions::new()
        .create_new(true)
        .write(true)
        .mode(0o600)
        .open(&path)
        .unwrap();
    let db = Connection::open(&path).unwrap();
    db.execute_batch(MIGRATIONS[0]).unwrap();
    db.pragma_update(None, "application_id", APPLICATION)
        .unwrap();
    db.pragma_update(None, "user_version", 1).unwrap();
    let mut old = Store {
        db,
        read_only: false,
        writer: Default::default(),
    };
    let original = record();
    old.save(&original).unwrap();
    drop(old);
    let current = home.open();
    assert_eq!(versions(&current.db).unwrap(), (APPLICATION, SCHEMA));
    assert!(current.get(original.run.id).unwrap() == original);
    let copy = fs::read_dir(&home.0)
        .unwrap()
        .map(|e| e.unwrap().path())
        .find(|path| {
            path.file_name()
                .unwrap()
                .to_string_lossy()
                .starts_with("before-v1-")
        })
        .unwrap();
    private(&copy, false).unwrap();
    let read = Connection::open_with_flags(copy, OpenFlags::SQLITE_OPEN_READ_ONLY).unwrap();
    assert_eq!(versions(&read).unwrap(), (APPLICATION, 1));
    let saved = Store {
        db: read,
        read_only: true,
        writer: Default::default(),
    };
    assert!(saved.get(original.run.id).unwrap() == original);
}

#[test]
fn disk_full_rolls_back_the_entire_projection() {
    let home = Home::new();
    let mut db = home.open();
    let good = record();
    db.save(&good).unwrap();
    let pages: i64 = db
        .db
        .query_row("PRAGMA page_count", [], |r| r.get(0))
        .unwrap();
    db.db.pragma_update(None, "max_page_count", pages).unwrap();
    let mut large = record();
    large.evidence[0].content = Some("a".repeat(128 * 1024));
    assert_eq!(db.save(&large), Err(Error::StorageFull));
    drop(db);
    let reopened = home.open();
    assert!(reopened.get(good.run.id).unwrap() == good);
    assert!(matches!(reopened.get(large.run.id), Err(Error::Missing)));
    assert_eq!(reopened.history().unwrap().len(), 1);
}

#[test]
fn failed_upgrade_rolls_back_and_keeps_readable_neighbors_and_backup() {
    let home = Home::new();
    let mut db = home.open();
    let good = record();
    db.save(&good).unwrap();
    // Recreate an older version with a conflicting table in the next migration.
    db.db.pragma_update(None, "user_version", 14).unwrap();
    drop(db);
    fs::remove_file(home.0.join("history.authority")).unwrap();
    let mut reopened = home.open();
    assert!(reopened.read_only());
    assert_eq!(versions(&reopened.db).unwrap(), (APPLICATION, 14));
    assert!(home.open().read_only());
    let backups = fs::read_dir(&home.0)
        .unwrap()
        .map(|e| e.unwrap().file_name())
        .filter(|name| {
            name.to_string_lossy().starts_with("before-v14-")
                && name.to_string_lossy().ends_with(".db")
        })
        .count();
    assert_eq!(backups, 1);
    assert!(reopened.get(good.run.id).unwrap() == good);
    assert_eq!(reopened.save(&record()), Err(Error::ReadOnly));
}

#[test]
fn an_integrity_failure_stops_writes_without_hiding_an_intact_record() {
    let home = Home::new();
    let mut db = home.open();
    let good = record();
    db.save(&good).unwrap();
    db.db
        .execute_batch(
            "PRAGMA foreign_keys=OFF; PRAGMA ignore_check_constraints=ON;
        INSERT INTO history(run_id,started,title,trials) VALUES('invalid',1,'bad',-3);",
        )
        .unwrap();
    drop(db);
    let mut reopened = home.open();
    assert!(reopened.read_only());
    assert!(reopened.get(good.run.id).unwrap() == good);
    assert_eq!(reopened.save(&record()), Err(Error::ReadOnly));
}

#[test]
fn a_pinned_reader_bounds_log_growth_until_checkpoint() {
    let mut f = crate::runtime::tests::Fixture::new();
    let reader = Store::open(&f.dir).unwrap();
    let db = &mut f.db;
    let request = crate::run::request_id("pinned").unwrap();
    db.db
        .execute(
            "INSERT INTO requests(id,principal,payload,plan,grant_id,owner,started,status)
         SELECT ?1,principal,?2,plan,id,?3,0,'active' FROM stage_grants",
            params![
                request.to_string(),
                Digest::text("payload").to_string(),
                f.request.owner.to_string()
            ],
        )
        .unwrap();
    assert_eq!(db.lookup("pinned").unwrap().status, "active");
    reader
        .db
        .execute_batch("BEGIN; SELECT count(*) FROM history;")
        .unwrap();
    let mut wrote = 0;
    for _ in 0..50 {
        let mut big = record();
        big.evidence[0].content = Some("x".repeat(512 * 1024));
        match db.save(&big) {
            Err(Error::Busy) => break,
            result => {
                result.unwrap();
                wrote += 1;
            }
        }
    }
    assert!((1..50).contains(&wrote));
    assert_eq!(db.save(&record()), Err(Error::Busy));
    assert_eq!(db.stop("pinned").unwrap().status, "cancelled");
    assert!(fs::metadata(f.dir.join("history.db-wal")).unwrap().len() < 10 * 1024 * 1024);
    reader.db.execute_batch("ROLLBACK").unwrap();
    assert_eq!(reader.lookup("pinned").unwrap().status, "cancelled");
    db.save(&record()).unwrap();
    assert_eq!(db.history().unwrap().len(), wrote + 1);
}

#[test]
fn opening_while_other_handles_close_never_loses_a_sidecar() {
    let home = Home::new();
    drop(home.open());
    std::thread::scope(|scope| {
        for _ in 0..2 {
            scope.spawn(|| {
                for _ in 0..20 {
                    let mut db = home.open();
                    assert!(!db.read_only());
                    db.save(&record()).unwrap();
                }
            });
        }
    });
    assert_eq!(home.open().history().unwrap().len(), 40);
}

#[test]
fn interrupted_publication_uses_only_the_committed_nonce() {
    for committed in [false, true] {
        let home = Home::new();
        let db = home.open();
        let path = home.0.join("history.authority");
        let old = fs::read(&path).unwrap();
        let tx = db.immediate().unwrap();
        let _staged = authority::stage(&tx).unwrap();
        if committed {
            tx.commit().unwrap()
        } else {
            tx.rollback().unwrap()
        }
        drop(db);
        let mut reopened = home.open();
        assert!(!reopened.read_only());
        assert_eq!(fs::read(&path).unwrap() != old, committed);
        fs::set_permissions(&path, fs::Permissions::from_mode(0o600)).unwrap();
        reopened.save(&record()).unwrap();
    }
}

#[test]
fn read_only_memory_snapshot_keeps_the_review_pair_and_deltas() {
    use crate::{
        draft::{Conditions, Setup},
        run::Launch,
        runtime::tests::Fixture,
    };
    let mut f = Fixture::with_setup(Setup {
        conditions: Conditions::Compare,
        count: 1,
        ..Setup::default()
    });
    let plan = f.request.plan;
    let mut policy =
        f.db.grant_policy(plan, &f.db.review(plan).unwrap())
            .unwrap();
    policy.expires = i64::MAX;
    let grant = f.db.apply_grant(policy).unwrap();
    let receipt =
        f.db.launch(&Launch {
            plan,
            approval: plan,
            grant,
            key: "snapshot",
        })
        .unwrap();
    assert_eq!(receipt.status, "complete");
    let (a, b) = (receipt.runs[0], receipt.runs[1]);
    let snapshot = |s: &Store| {
        assert_eq!(s.history().unwrap().len(), 2);
        assert_eq!(s.review(plan).unwrap().estimate.judge_attempts, 0);
        let pair = s.compare(a, b, None, None).unwrap();
        assert!(pair.reasons.is_empty());
        serde_json::json!([
            s.inspect(a, None).unwrap(),
            s.inspect(b, None).unwrap(),
            pair
        ])
    };
    let expected = snapshot(&f.db);
    let mut db = Connection::open_in_memory().unwrap();
    rusqlite::backup::Backup::new(&f.db.db, &mut db)
        .unwrap()
        .step(-1)
        .unwrap();
    drop(f);
    db.pragma_update(None, "query_only", true).unwrap();
    let mut copy = Store {
        db,
        read_only: true,
        writer: Default::default(),
    };
    assert_eq!(snapshot(&copy), expected);
    assert_eq!(copy.save(&record()), Err(Error::ReadOnly));
}
