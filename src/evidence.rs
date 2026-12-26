//! Only a verified, audience-specific projection can leave the evidence store.
mod projection;
pub(crate) mod structured;
use crate::{
    identity::{ActivityId, Digest},
    input,
    store::{self, Store},
};
pub use projection::JudgePacket;
use rusqlite::params;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Scope {
    pub job: ActivityId,
    pub trial: ActivityId,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Audience {
    Public,
    Reviewer,
    Verifier,
    Restricted,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Answer,
    Patch,
    Observation,
    HiddenInput,
    Reason,
    Summary,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum State {
    Complete,
    Missing,
    Redacted,
    Truncated,
    Withheld,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Header {
    schema: u32,
    scope: Scope,
    kind: Kind,
    audience: Audience,
    state: State,
    bytes: usize,
    digest: Option<Digest>,
    sources: Vec<Digest>,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Error {
    Store(store::Error),
    Changed,
    WrongScope,
    WrongKind,
    Incomplete(State),
    Restricted,
}
type Result<T> = std::result::Result<T, Error>;
impl From<store::Error> for Error {
    fn from(e: store::Error) -> Self {
        Self::Store(e)
    }
}
impl From<rusqlite::Error> for Error {
    fn from(e: rusqlite::Error) -> Self {
        Self::Store(e.into())
    }
}

/// This is the only displayable representation. An excerpt never replaces stored evidence.
#[derive(Serialize, PartialEq, Eq)]
pub struct View {
    pub id: Digest,
    pub kind: Kind,
    pub state: State,
    pub excerpt: bool,
    pub text: Option<String>,
}

pub struct Artifact {
    header: Header,
    body: Option<String>,
}

fn safe(text: &str) -> bool {
    if input::check_text(text).is_err() {
        return false;
    }
    // Screen decoded keys and values if the artifact is a structured response.
    match serde_json::from_str::<serde_json::Value>(text) {
        Ok(value) => structured::unique(text) && store::encode(&value).is_ok(),
        Err(_) => serde_json::from_str::<serde::de::IgnoredAny>(text).is_err(),
    }
}

impl Artifact {
    fn capture(
        scope: Scope,
        kind: Kind,
        audience: Audience,
        content: Option<&str>,
        limit: usize,
    ) -> Self {
        let state = match content {
            _ if audience == Audience::Restricted => State::Withheld,
            None | Some("") => State::Missing,
            Some(s) if s.len() > limit.min(input::FILE_LIMIT) => State::Truncated,
            Some(s) if !safe(s) => State::Redacted,
            Some(_) => State::Complete,
        };
        // Discard the entire unsafe payload, including any partial secret at a cut.
        let body = content.filter(|_| state == State::Complete);
        Self {
            header: Header {
                schema: 1,
                scope,
                kind,
                audience,
                state,
                bytes: body.map_or(0, str::len),
                digest: body.map(|s| Digest::bytes(s.as_bytes())),
                sources: vec![],
            },
            body: body.map(String::from),
        }
    }

    pub fn answer(scope: Scope, content: Option<&str>, limit: usize) -> Self {
        Self::capture(scope, Kind::Answer, Audience::Reviewer, content, limit)
    }
    pub fn patch(scope: Scope, content: Option<&str>, limit: usize) -> Self {
        Self::capture(scope, Kind::Patch, Audience::Reviewer, content, limit)
    }
    pub(crate) fn verifier(scope: Scope, text: &str, limit: usize) -> Self {
        Self::capture(
            scope,
            Kind::Observation,
            Audience::Verifier,
            Some(text),
            limit,
        )
    }
    pub fn observation(scope: Scope, content: &str, limit: usize) -> Self {
        Self::capture(
            scope,
            Kind::Observation,
            Audience::Reviewer,
            Some(content),
            limit,
        )
    }
    pub fn hidden_input(scope: Scope) -> Self {
        Self::capture(scope, Kind::HiddenInput, Audience::Restricted, None, 0)
    }
    pub fn public_summary(scope: Scope, summary: Summary) -> Self {
        let text = match summary {
            Summary::Unavailable => "Required evidence unavailable.",
            Summary::Different => "Output differed from the expected result.",
            Summary::Matched => "Output matched the expected result.",
        };
        Self::capture(
            scope,
            Kind::Summary,
            Audience::Public,
            Some(text),
            input::FILE_LIMIT,
        )
    }

    pub fn state(&self) -> State {
        self.header.state
    }
    fn id(&self) -> Result<Digest> {
        Ok(Digest::document(store::encode(&self.header)?.as_bytes()))
    }
}

#[derive(Clone, Copy)]
pub enum Summary {
    Unavailable,
    Different,
    Matched,
}

impl Store {
    pub fn retain(&mut self, artifact: &Artifact) -> Result<Digest> {
        let tx = self.write()?;
        let id = save(&tx, artifact)?;
        tx.commit()?;
        Ok(id)
    }

    fn verified(&self, scope: Scope, id: Digest) -> Result<Artifact> {
        let (header, body): (String, Option<String>) = self.db.query_row(
            "SELECT header,body FROM artifacts WHERE id=?1",
            [id.to_string()],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )?;
        let header: Header = store::decode(&header)?;
        if header.scope != scope {
            return Err(Error::WrongScope);
        }
        if header.schema != 1
            || (header.state == State::Complete) != body.is_some()
            || header.bytes != body.as_ref().map_or(0, String::len)
            || header.digest != body.as_ref().map(|s| Digest::bytes(s.as_bytes()))
            || body
                .as_ref()
                .is_some_and(|s| s.len() > input::FILE_LIMIT || !safe(s))
        {
            return Err(Error::Changed);
        }
        let artifact = Artifact { header, body };
        if artifact.id()? != id {
            return Err(Error::Changed);
        }
        Ok(artifact)
    }

    pub fn reason(&self, scope: Scope, sources: &[Digest], text: &str) -> Result<Artifact> {
        if sources.is_empty() {
            return Err(Error::Incomplete(State::Missing));
        }
        // Free-form explanations start reviewer-only. Public summaries use fixed phrases.
        let mut audience = Audience::Reviewer;
        for source in sources {
            audience = audience.max(self.verified(scope, *source)?.header.audience);
        }
        let mut reason =
            Artifact::capture(scope, Kind::Reason, audience, Some(text), input::FILE_LIMIT);
        reason.header.sources = sources.to_vec();
        Ok(reason)
    }

    pub fn required(&self, scope: Scope, id: Digest, kind: Kind) -> Result<String> {
        let item = self.verified(scope, id)?;
        if item.header.kind != kind {
            return Err(Error::WrongKind);
        }
        if item.header.audience == Audience::Restricted {
            return Err(Error::Restricted);
        }
        item.body.ok_or(Error::Incomplete(item.header.state))
    }

    pub fn view_artifact(
        &self,
        scope: Scope,
        id: Digest,
        audience: Audience,
        limit: usize,
    ) -> Result<View> {
        let item = self.verified(scope, id)?;
        let kind = item.header.kind;
        if audience < item.header.audience || item.header.audience >= Audience::Verifier {
            return Ok(View {
                id,
                kind,
                state: State::Withheld,
                excerpt: false,
                text: None,
            });
        }
        let mut text = item.body;
        let mut excerpt = false;
        if let Some(body) = &mut text
            && body.len() > limit
        {
            body.truncate(body.floor_char_boundary(limit));
            excerpt = true;
        }
        Ok(View {
            id,
            kind,
            state: item.header.state,
            excerpt,
            text,
        })
    }
}

pub(crate) fn save(db: &rusqlite::Connection, artifact: &Artifact) -> Result<Digest> {
    let id = artifact.id()?;
    let header = store::encode(&artifact.header)?;
    let inserted = db.execute(
        "INSERT INTO artifacts VALUES(?1,?2,?3) ON CONFLICT(id) DO NOTHING",
        params![id.to_string(), header, artifact.body],
    )?;
    if inserted == 0 {
        let matches: bool = db.query_row(
            "SELECT header=?2 AND body IS ?3 FROM artifacts WHERE id=?1",
            params![id.to_string(), header, artifact.body],
            |r| r.get(0),
        )?;
        if !matches {
            return Err(Error::Changed);
        }
    }
    Ok(id)
}
