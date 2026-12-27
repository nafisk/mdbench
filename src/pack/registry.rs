//! Local, revision-pinned releases. Removing an active name never removes its history.
use super::{Pack, Track, Validation, Verifier};
use crate::{
    identity::Digest,
    input::{self, Root},
    store::{self, Error, Result, Store},
};
use rusqlite::{Connection, OptionalExtension, params};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, PartialEq, Eq, serde::Serialize)]
pub struct Installed {
    pub source: String,
    pub release: String,
    pub revision: Digest,
    pub track: Track,
    pub cached: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Retire,
    Quarantine,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Notice {
    pub number: i64,
    pub affected: Digest,
    pub action: Action,
    pub reason: String,
}

fn note(text: &str) -> Result<()> {
    if text.trim().is_empty() || text.len() > 4096 {
        return Err(Error::UnsafeData);
    }
    input::check_text(text).map_err(|_| Error::UnsafeData)
}

impl Store {
    pub fn install_pack(&mut self, pack: &Pack) -> Result<()> {
        self.install_if(pack, None)
    }

    pub(crate) fn install_if(&mut self, pack: &Pack, expect_active: Option<bool>) -> Result<()> {
        let m = pack.manifest();
        note(&m.source)?;
        note(&m.release)?;
        let revision = pack.revision().to_string();
        let manifest = store::encode(m)?;
        for case in &m.cases {
            if case.validation == Validation::ControlsV1 && case.verifier == Verifier::RecordedV1 {
                pack.recording(&case.id).map_err(|_| Error::UnsafeData)?;
            }
        }
        let cache = m.terms.cache;
        let tx = self.admission()?;
        if let Some(expect) = expect_active {
            let active: bool = tx.query_row(
                "SELECT EXISTS(SELECT 1 FROM active_packs WHERE source=?1)",
                [&m.source],
                |r| r.get(0),
            )?;
            if active != expect {
                return Err(Error::Missing);
            }
        }
        let inserted = tx.execute(
            "INSERT INTO pack_revisions VALUES(?1,?2,?3,?4,?5,?6,?7,?8)
             ON CONFLICT(revision) DO NOTHING",
            params![
                revision,
                m.source,
                m.release,
                store::encode(&m.track)?,
                m.terms.license,
                cache,
                m.terms.redistribute,
                cache.then_some(manifest)
            ],
        )?;
        if inserted > 0 {
            for asset in &m.assets {
                let text = pack.review_asset(&asset.path).ok_or(Error::Missing)?;
                let digest = Digest::bytes(text.as_bytes());
                tx.execute(
                    "INSERT INTO pack_files VALUES(?1,?2,?3,?4,?5,?6)",
                    params![
                        revision,
                        asset.path,
                        digest.to_string(),
                        text.len() as i64,
                        asset.private,
                        cache.then_some(text)
                    ],
                )?;
            }
            // All links, including those to later members, must resolve before commit.
            tx.execute_batch("PRAGMA defer_foreign_keys=ON")?;
            for (upstream, digest) in &pack.cases {
                let link = m.lineage.iter().find(|l| &l.case == upstream);
                let parent = link.map(|l| l.parent.to_string());
                let replaces = link.is_some_and(|l| l.replaces);
                let change = link.map(|l| Digest::text(&l.changes).to_string());
                let id = digest.to_string();
                tx.execute("INSERT INTO case_pins VALUES(?1,?2,?3,?4,?5,?6) ON CONFLICT(digest) DO NOTHING",
                    params![id,m.source,upstream,parent,replaces,change])?;
                let consistent: bool = tx.query_row(
                    "SELECT source=?2 AND upstream=?3 AND parent IS ?4
                     AND replaces=?5 AND changes_digest IS ?6 FROM case_pins WHERE digest=?1",
                    params![id, m.source, upstream, parent, replaces, change],
                    |r| r.get(0),
                )?;
                if !consistent && link.is_some() {
                    return Err(Error::UnsafeData);
                }
                tx.execute(
                    "INSERT INTO pack_members VALUES(?1,?2,?3)",
                    params![revision, upstream, id],
                )?;
            }
        }
        for link in &m.lineage {
            // Reject both a missing external ancestor and an intra-release cycle.
            notices(&tx, pack.cases[&link.case])?;
        }
        // Reinstall also backfills older pins without changing their ancestry.
        for case in &m.cases {
            let files = pack.files_for_case(&case.id, true).ok_or(Error::Missing)?;
            for path in files.keys() {
                tx.execute(
                    "INSERT INTO case_assets VALUES(?1,?2,?3) ON CONFLICT DO NOTHING",
                    params![revision, case.id, path],
                )?;
            }
        }
        if pack.revision() != crate::author::pool_revision() {
            tx.execute(
                "INSERT INTO active_packs VALUES(?1,?2)
                 ON CONFLICT(source) DO UPDATE SET revision=excluded.revision",
                params![m.source, revision],
            )?;
        }
        store::commit_authority(tx)?;
        Ok(())
    }

    pub fn remove_pack(&mut self, source: &str) -> Result<()> {
        let tx = self.write()?;
        if tx.execute("DELETE FROM active_packs WHERE source=?1", [source])? == 0 {
            return Err(Error::Missing);
        }
        store::commit_authority(tx)?;
        Ok(())
    }

    pub fn installed(&self) -> Result<Vec<Installed>> {
        let mut stmt = self.db.prepare(
            "SELECT p.source,p.release,p.revision,p.track,p.cacheable
             FROM active_packs a JOIN pack_revisions p
             ON a.revision=p.revision AND a.source=p.source ORDER BY p.source",
        )?;
        let mut rows = stmt.query([])?;
        let mut out = Vec::new();
        while let Some(r) = rows.next()? {
            let source: String = r.get(0)?;
            let release: String = r.get(1)?;
            note(&source)?;
            note(&release)?;
            out.push(Installed {
                source,
                release,
                revision: r.get::<_, String>(2)?.parse().map_err(|_| Error::Corrupt)?,
                track: serde_json::from_str(&r.get::<_, String>(3)?).map_err(|_| Error::Corrupt)?,
                cached: r.get(4)?,
            });
        }
        Ok(out)
    }

    /// Public lookup cannot expose a private reference, even by exact path.
    pub fn pinned_file(
        &self,
        revision: Digest,
        path: &str,
        local: Option<&Root>,
    ) -> Result<String> {
        self.resolve_file(revision, path, local, false)
    }

    fn resolve_file(
        &self,
        revision: Digest,
        path: &str,
        local: Option<&Root>,
        review: bool,
    ) -> Result<String> {
        let mut stmt = self.db.prepare(
            "SELECT f.path,f.private,f.digest,f.size,f.body,p.cacheable
             FROM pack_files f JOIN pack_revisions p USING(revision)
             WHERE f.revision=?1 AND f.path=?2",
        )?;
        let mut rows = stmt.query(params![revision.to_string(), path])?;
        let row = rows.next()?.ok_or(Error::Missing)?;
        if row.get::<_, bool>(1)? && !review {
            return Err(Error::UnsafeData);
        }
        Self::read_asset(row, path, local)
    }

    fn read_asset(row: &rusqlite::Row<'_>, path: &str, local: Option<&Root>) -> Result<String> {
        let digest: String = row.get(2)?;
        let size: i64 = row.get(3)?;
        let body: Option<String> = row.get(4)?;
        let cached: bool = row.get(5)?;
        if cached != body.is_some() {
            return Err(Error::Corrupt);
        }
        let size = usize::try_from(size).map_err(|_| Error::Corrupt)?;
        if size > input::FILE_LIMIT {
            return Err(Error::TooLarge);
        }
        let text = match body {
            Some(text) => text,
            None => local
                .ok_or(Error::Missing)?
                .read(path, input::FILE_LIMIT)
                .map_err(|e| match e {
                    input::Error::Unreadable => Error::Missing,
                    input::Error::TooLarge | input::Error::Changed => Error::Corrupt,
                    _ => Error::UnsafeData,
                })?,
        };
        if text.len() != size || Digest::bytes(text.as_bytes()).to_string() != digest {
            return Err(Error::Corrupt);
        }
        input::check_text(&text).map_err(|_| Error::UnsafeData)?;
        Ok(text)
    }

    /// Resolve just one pinned case, including its transitive inputs. Full review also
    /// checks private assets but returns only the public projection for the candidate.
    pub fn pinned_case(
        &self,
        revision: Digest,
        id: &str,
        local: Option<&Root>,
    ) -> Result<BTreeMap<String, String>> {
        let mut files = self.indexed_assets(revision, id, local, None)?;
        if files.is_empty() {
            // Revisions installed before the case index can still be resolved in full.
            let pack = self.pinned_pack(revision, local)?;
            files = pack
                .public_files(id)
                .ok_or(Error::Missing)?
                .into_iter()
                .map(|(k, v)| (k.to_owned(), v.to_owned()))
                .collect();
        }
        Ok(files)
    }

    fn indexed_assets(
        &self,
        revision: Digest,
        id: &str,
        local: Option<&Root>,
        definitions: Option<&BTreeMap<&str, &super::Asset>>,
    ) -> Result<BTreeMap<String, String>> {
        let mut stmt = self.db.prepare(
            "SELECT f.path,f.private,f.digest,f.size,f.body,p.cacheable
             FROM case_assets a JOIN pack_files f USING(revision,path)
             JOIN pack_revisions p USING(revision)
             WHERE a.revision=?1 AND a.upstream=?2 ORDER BY a.path",
        )?;
        let mut rows = stmt.query(params![revision.to_string(), id])?;
        let mut files = BTreeMap::new();
        let mut remaining = super::PACK_LIMIT;
        while let Some(row) = rows.next()? {
            let path: String = row.get(0)?;
            let private: bool = row.get(1)?;
            let body = Self::read_asset(row, &path, local)?;
            remaining = remaining.checked_sub(body.len()).ok_or(Error::TooLarge)?;
            if let Some(defs) = definitions {
                if defs.get(path.as_str()).ok_or(Error::Corrupt)?.private != private {
                    return Err(Error::Corrupt);
                }
            } else if private {
                continue;
            }
            files.insert(path, body);
        }
        Ok(files)
    }

    /// Only the selected assets are loaded. The review pins the original manifest
    /// and draft, so the case index alone can never authorize a file.
    pub(crate) fn reviewed_pack(
        &self,
        review: &crate::plan::review::Review,
        only: Option<&str>,
    ) -> Result<Pack> {
        let revision = review.candidate.source().revision;
        let manifest = self.grading_manifest(review)?;
        let draft = self.draft(review.draft, Some(review.candidate.draft_revision()))?;
        if Digest::document(store::encode(&draft)?.as_bytes()) != review.draft_digest
            || draft.source().revision != revision
        {
            return Err(Error::Corrupt);
        }
        let defs: BTreeMap<_, _> = manifest
            .assets
            .iter()
            .map(|a| (a.path.as_str(), a))
            .collect();
        let mut assets = BTreeMap::new();
        let mut cases = BTreeMap::new();
        for item in draft.rows() {
            if only.is_some_and(|id| id != item.id) {
                continue;
            }
            let Some(pin) = item.origin else { continue };
            let case = manifest
                .cases
                .iter()
                .find(|c| c.id == item.id)
                .ok_or(Error::Corrupt)?;
            let files = self.indexed_assets(revision, &item.id, None, Some(&defs))?;
            if files.is_empty()
                && !self.db.query_row(
                    "SELECT EXISTS(SELECT 1 FROM case_assets WHERE revision=?1)",
                    [revision.to_string()],
                    |r| r.get::<_, bool>(0),
                )?
            {
                return self.pinned_pack(revision, None);
            }
            let mut hashes = BTreeMap::new();
            let actual = super::case_digest(
                case,
                Digest::text(&manifest.source),
                &defs,
                &files,
                &mut hashes,
            )
            .map_err(|_| Error::Corrupt)?;
            if actual != pin || hashes.len() != files.len() {
                return Err(Error::Corrupt);
            }
            cases.insert(item.id.clone(), pin);
            assets.extend(files);
        }
        if only.is_some_and(|id| !cases.contains_key(id)) {
            return Err(Error::Missing);
        }
        Ok(Pack {
            manifest,
            revision,
            cases,
            assets,
        })
    }

    pub fn pinned_pack(&self, revision: Digest, local: Option<&Root>) -> Result<Pack> {
        let body: Option<String> = self.db.query_row(
            "SELECT manifest FROM pack_revisions WHERE revision=?1",
            [revision.to_string()],
            |r| r.get(0),
        )?;
        let text = match body {
            Some(text) => text,
            None => local
                .ok_or(Error::Missing)?
                .read("pack.json", input::FILE_LIMIT)
                .map_err(|_| Error::Missing)?,
        };
        Pack::read(&text, Some(revision), |path, _| {
            self.resolve_file(revision, path, local, true)
                .map_err(|_| super::Error::Dependency)
        })
        .map_err(|_| Error::Corrupt)
    }

    /// Trusted operator action. Never derive a notice or a clearance from an installed manifest.
    pub fn notify_case(&mut self, digest: Digest, action: Action, reason: &str) -> Result<i64> {
        note(reason)?;
        let tx = self.write()?;
        tx.execute(
            "INSERT INTO notices(digest,quarantine,reason) VALUES(?1,?2,?3)",
            params![digest.to_string(), action == Action::Quarantine, reason],
        )?;
        let id = tx.last_insert_rowid();
        if action == Action::Quarantine {
            let mut active = tx.prepare(
                "SELECT r.owner,d.document FROM requests r JOIN review_plans p ON r.plan=p.id
                JOIN drafts d ON d.id=p.draft_id AND d.revision=p.revision WHERE r.status='active'",
            )?;
            let rows = active
                .query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?
                .collect::<rusqlite::Result<Vec<_>>>()?;
            for (owner, document) in rows {
                let Ok(draft) = store::decode::<crate::draft::Draft>(&document) else {
                    crate::run::interrupt_owner(&tx, &owner, "Invalid draft.", false)?;
                    continue;
                };
                for pin in draft.rows().iter().filter_map(|row| row.origin) {
                    if notices(&tx, pin)?.iter().any(|n| n.number == id) {
                        crate::run::interrupt_owner(&tx, &owner, "Case quarantined.", false)?;
                        break;
                    }
                }
            }
        }
        store::commit_authority(tx)?;
        Ok(id)
    }

    pub fn successors(&self, digest: Digest) -> Result<Vec<Digest>> {
        let mut stmt = self.db.prepare(
            "SELECT DISTINCT p.digest FROM case_pins p JOIN pack_members m ON p.digest=m.digest
             JOIN active_packs a ON a.revision=m.revision
             WHERE p.parent=?1 AND p.replaces=1 AND p.source=(SELECT source FROM case_pins WHERE digest=?1)
             ORDER BY p.digest",
        )?;
        let mut allowed = vec![];
        for row in stmt.query_map([digest.to_string()], |r| r.get::<_, String>(0))? {
            let id = row?.parse().map_err(|_| Error::Corrupt)?;
            if self.case_notices(id)?.is_empty() {
                allowed.push(id);
            }
        }
        Ok(allowed)
    }

    pub fn case_notices(&self, digest: Digest) -> Result<Vec<Notice>> {
        notices(&self.db, digest)
    }

    pub fn auto_eligible(&self, revision: Digest) -> Result<BTreeSet<String>> {
        let mut stmt = self.db.prepare(
            "SELECT upstream,digest FROM pack_members
             JOIN active_packs USING(revision) WHERE revision=?1",
        )?;
        let mut rows = stmt.query([revision.to_string()])?;
        let mut active = BTreeSet::new();
        while let Some(row) = rows.next()? {
            let digest = row
                .get::<_, String>(1)?
                .parse()
                .map_err(|_| Error::Corrupt)?;
            if self.case_notices(digest)?.is_empty() {
                active.insert(row.get(0)?);
            }
        }
        Ok(active)
    }

    pub fn review_fix(&mut self, successor: Digest, number: i64, review: &str) -> Result<()> {
        note(review)?;
        let tx = self.write()?;
        let replaces: bool = tx.query_row(
            "SELECT replaces FROM case_pins WHERE digest=?1",
            [successor.to_string()],
            |r| r.get(0),
        )?;
        if !replaces
            || !notices(&tx, successor)?.iter().any(|n| {
                n.number == number && n.action == Action::Quarantine && n.affected != successor
            })
        {
            return Err(Error::UnsafeData);
        }
        tx.execute(
            "INSERT INTO reviewed_fixes VALUES(?1,?2,?3)",
            params![successor.to_string(), number, review],
        )?;
        store::commit_authority(tx)?;
        Ok(())
    }
}

/// Walk the immutable lineage, gathering only clearances on this branch and issue.
pub(crate) fn notices(db: &Connection, digest: Digest) -> Result<Vec<Notice>> {
    let mut current = Some(digest.to_string());
    let mut cleared = BTreeSet::new();
    let mut visited = BTreeSet::new();
    let mut result = Vec::new();
    while let Some(id) = current {
        if !visited.insert(id.clone()) {
            return Err(Error::Corrupt);
        }
        let affected: Digest = id.parse().map_err(|_| Error::Corrupt)?;
        let mut fixes = db.prepare("SELECT notice FROM reviewed_fixes WHERE successor=?1")?;
        for number in fixes.query_map([&id], |row| row.get::<_, i64>(0))? {
            cleared.insert(number?);
        }
        let mut stmt = db.prepare(
            "SELECT number,quarantine,reason FROM notices WHERE digest=?1 ORDER BY number",
        )?;
        let mut rows = stmt.query([&id])?;
        while let Some(row) = rows.next()? {
            let number: i64 = row.get(0)?;
            let quarantine: bool = row.get(1)?;
            if cleared.contains(&number) || (!quarantine && affected != digest) {
                continue;
            }
            let reason: String = row.get(2)?;
            note(&reason)?;
            result.push(Notice {
                number,
                affected,
                action: if quarantine {
                    Action::Quarantine
                } else {
                    Action::Retire
                },
                reason,
            });
        }
        current = db
            .query_row("SELECT parent FROM case_pins WHERE digest=?1", [&id], |r| {
                r.get::<_, Option<String>>(0)
            })
            .optional()?
            .ok_or(Error::Missing)?;
    }
    Ok(result)
}

/// Only an explicit replacement link identifies a successor. Matching names identify edits.
#[derive(Debug, PartialEq, Eq)]
pub struct Change {
    pub upstream: String,
    pub before: Option<Digest>,
    pub after: Option<Digest>,
    pub replaces: Option<Digest>,
}

impl Store {
    pub fn pack_changes(&self, before: Digest, after: Digest) -> Result<Vec<Change>> {
        let source = |digest: Digest| -> Result<String> {
            Ok(self.db.query_row(
                "SELECT source FROM pack_revisions WHERE revision=?1",
                [digest.to_string()],
                |r| r.get(0),
            )?)
        };
        if source(before)? != source(after)? {
            return Err(Error::UnsafeData);
        }
        let mut stmt = self.db.prepare(
            "WITH names AS (SELECT DISTINCT upstream FROM pack_members WHERE revision IN (?1,?2))
             SELECT names.upstream, old.digest, new.digest, CASE WHEN p.replaces THEN p.parent END
             FROM names
             LEFT JOIN pack_members old ON old.upstream=names.upstream AND old.revision=?1
             LEFT JOIN pack_members new ON new.upstream=names.upstream AND new.revision=?2
             LEFT JOIN case_pins p ON p.digest=new.digest
             WHERE old.digest IS NOT new.digest ORDER BY names.upstream",
        )?;
        let mut rows = stmt.query(params![before.to_string(), after.to_string()])?;
        let mut changes = Vec::new();
        while let Some(row) = rows.next()? {
            let pin = |index: usize| -> Result<Option<Digest>> {
                row.get::<_, Option<String>>(index)?
                    .map(|s| s.parse().map_err(|_| Error::Corrupt))
                    .transpose()
            };
            changes.push(Change {
                upstream: row.get(0)?,
                before: pin(1)?,
                after: pin(2)?,
                replaces: pin(3)?,
            });
        }
        Ok(changes)
    }
}
