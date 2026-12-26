//! Draft edits append a revision within the same transaction that checks the expected one.
use super::{Custom, Draft, Error};
use crate::{
    identity::{ActivityId, Digest},
    pack::registry::notices,
    store::{self, Store},
};
use rusqlite::{Connection, params};

pub enum Edit {
    Change(usize, Custom),
    Add(String, Custom),
    Remove(usize),
    Replace(usize, String),
    Resize(usize),
}

#[derive(Debug, PartialEq, Eq)]
pub enum EditError {
    Store(store::Error),
    Draft(Error),
    Stale,
    Ineligible,
}
impl From<store::Error> for EditError {
    fn from(e: store::Error) -> Self {
        Self::Store(e)
    }
}
impl From<Error> for EditError {
    fn from(e: Error) -> Self {
        Self::Draft(e)
    }
}

fn load(db: &Connection, id: ActivityId, at: Option<u64>) -> store::Result<Draft> {
    let at = at
        .map(i64::try_from)
        .transpose()
        .map_err(|_| store::Error::Missing)?;
    let (n, digest, body): (i64, String, String) = db.query_row(
        "SELECT revision,digest,document FROM drafts WHERE id=?1 AND (?2 IS NULL OR revision=?2)
         ORDER BY revision DESC LIMIT 1",
        params![id.to_string(), at],
        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
    )?;
    let draft: Draft = store::decode(&body)?;
    if u64::try_from(n) != Ok(draft.revision())
        || digest != Digest::document(body.as_bytes()).to_string()
    {
        return Err(store::Error::Corrupt);
    }
    Ok(draft)
}

impl Store {
    pub fn draft(&self, id: ActivityId, at: Option<u64>) -> store::Result<Draft> {
        load(&self.db, id, at)
    }

    pub fn edit_draft(
        &mut self,
        id: ActivityId,
        expected: u64,
        edit: Edit,
    ) -> Result<Draft, EditError> {
        let tx = self.write()?;
        let mut draft = load(&tx, id, None)?;
        if draft.revision() != expected {
            return Err(EditError::Stale);
        }
        let case = |index: usize| {
            index
                .checked_sub(1)
                .and_then(|i| draft.rows.get(i))
                .map(|r| r.id.clone())
                .ok_or(Error::UnknownCase)
        };
        match edit {
            Edit::Change(index, custom) => draft.edit(&case(index)?, custom)?,
            Edit::Add(name, custom) => draft.add(&name, custom)?,
            Edit::Remove(index) => draft.remove(&case(index)?)?,
            Edit::Replace(index, replacement) => {
                let pin = draft
                    .catalog
                    .iter()
                    .find(|r| r.id == replacement)
                    .and_then(|r| r.origin)
                    .ok_or(Error::UnknownCase)?;
                if !notices(&tx, pin)?.is_empty() {
                    return Err(EditError::Ineligible);
                }
                draft.replace(&case(index)?, &replacement)?;
            }
            Edit::Resize(count) => {
                if count == draft.rows.len() {
                    return Err(Error::InvalidCount.into());
                }
                let mut excluded = std::collections::BTreeSet::new();
                if count > draft.rows.len() {
                    for item in &draft.catalog {
                        if let Some(pin) = item.origin
                            && !notices(&tx, pin)?.is_empty()
                        {
                            excluded.insert(pin);
                        }
                    }
                }
                draft.resize_eligible(count, &[], |item| {
                    item.origin.is_none_or(|pin| !excluded.contains(&pin))
                })?;
            }
        }
        let body = store::encode(&draft)?;
        let digest = Digest::document(body.as_bytes());
        tx.execute(
            "INSERT INTO drafts VALUES(?1,?2,?3,?4)",
            params![
                id.to_string(),
                i64::try_from(draft.revision()).map_err(|_| EditError::Stale)?,
                digest.to_string(),
                body
            ],
        )
        .map_err(store::Error::from)?;
        tx.commit().map_err(store::Error::from)?;
        Ok(draft)
    }
}
