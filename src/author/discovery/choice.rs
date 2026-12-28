//! Model selection is a preference. Each external request needs its own approval.
use super::*;
use rusqlite::OptionalExtension;

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Choice {
    Astra,
    Neon,
    Both,
    Apple,
    Recorded,
}

impl Choice {
    pub const RUNNERS: [Self; 4] = [Self::Both, Self::Astra, Self::Neon, Self::Apple];
    pub const ALL: [Self; 5] = [
        Self::Both,
        Self::Astra,
        Self::Neon,
        Self::Apple,
        Self::Recorded,
    ];

    pub fn key(self) -> &'static str {
        match self {
            Self::Astra => "astra",
            Self::Neon => "neon",
            Self::Both => "both",
            Self::Apple => "apple",
            Self::Recorded => "recorded",
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            Self::Astra => "Astra",
            Self::Neon => "Neon XHigh",
            Self::Both => "Astra + Neon XHigh",
            Self::Apple => "Apple on device",
            Self::Recorded => "Recorded tests",
        }
    }
    pub fn external(self) -> bool {
        matches!(self, Self::Astra | Self::Neon | Self::Both)
    }

    pub fn status(self, checked: Option<&[Self]>) -> &'static str {
        match self {
            Self::Apple if ENABLED => "On device",
            Self::Apple => "Unavailable",
            Self::Recorded => "Offline",
            Self::Both if !installed(Self::Astra) || !installed(Self::Neon) => "Missing CLI",
            Self::Both => match checked {
                None => "Installed",
                Some(v) if v.contains(&Self::Astra) && v.contains(&Self::Neon) => "Checks OK",
                _ => "Check accounts",
            },
            _ if !installed(self) => "Missing CLI",
            _ if checked.is_none() => "Installed",
            _ if !checked.is_some_and(|v| v.contains(&self)) => "Check account",
            Self::Astra => "Signed in",
            Self::Neon => "Model listed",
        }
    }

    pub fn parse(name: &str) -> Result<Self> {
        Self::ALL
            .into_iter()
            .find(|m| m.key() == name)
            .ok_or_else(|| {
                Problem::invalid("model", "Choose astra, neon, both, apple or recorded.")
            })
    }
    pub fn details(self) -> &'static str {
        match self {
            Self::Astra => "Codex runs Astra in fresh sessions.",
            Self::Neon => "Antigravity runs Neon in fresh sessions.",
            Self::Both => "Astra drafts. Neon reviews. Both answer separately.",
            Self::Apple if ENABLED => "Local sessions on this Mac.",
            Self::Apple => "Requires the Apple on-device build.",
            Self::Recorded => "Practice with saved cases. No model calls.",
        }
    }

    pub(super) fn adapters(self) -> &'static [Adapter] {
        match self {
            Self::Astra => &[Adapter::Codex],
            Self::Neon => &[Adapter::Antigravity],
            Self::Both => &[Adapter::Codex, Adapter::Antigravity],
            Self::Apple => &[Adapter::Apple],
            Self::Recorded => &[],
        }
    }

    pub(super) fn route(self, stage: Stage, index: usize) -> Adapter {
        let adapters = self.adapters();
        match stage {
            Stage::Review => adapters[index % adapters.len()],
            Stage::Audit => *adapters.last().expect("authoring requires a model"),
            _ => adapters[0],
        }
    }

    pub fn identity(self) -> String {
        if self == Self::Recorded {
            return "recorded".into();
        }
        self.adapters()
            .iter()
            .map(|m| m.identity())
            .collect::<Vec<_>>()
            .join(" + ")
    }
}

impl Discovery {
    pub fn answer_model(&self, saved: Option<Choice>) -> Option<Choice> {
        saved
            .or_else(|| Choice::ALL.into_iter().find(|m| m.identity() == self.model))
            .filter(|m| *m != Choice::Recorded)
    }
}

impl Store {
    pub fn authoring_model(&self) -> Result<Option<Choice>> {
        if self.schema()? < 28 {
            return Ok(None);
        }
        let name: Option<String> = self
            .db
            .query_row("SELECT choice FROM authoring_model WHERE id=1", [], |r| {
                r.get(0)
            })
            .optional()?;
        name.as_deref().map(Choice::parse).transpose()
    }

    pub fn set_authoring_model(&self, choice: Choice) -> Result<()> {
        if crate::policy::grant::untrusted_job() {
            return Err(Problem::invalid(
                "restricted_job",
                "Use a trusted local session.",
            ));
        }
        if choice == Choice::Apple && !ENABLED {
            return Err(Problem::invalid("model", choice.details()));
        }
        let tx = self.immediate()?;
        tx.execute("INSERT INTO authoring_model VALUES(1,?1) ON CONFLICT(id) DO UPDATE SET choice=excluded.choice",[choice.key()])?;
        tx.commit()?;
        Ok(())
    }
}

#[derive(Clone, Copy)]
pub struct Plan {
    pub choice: Choice,
    pub count: usize,
    pub previous: Option<ActivityId>,
    pub id: Digest,
}

impl Plan {
    pub fn new(
        skill: &Snapshot,
        count: usize,
        earlier: Option<&Discovery>,
        choice: Choice,
    ) -> Result<Self> {
        scope(skill, count)?;
        if choice == Choice::Recorded {
            return Err(Problem::invalid(
                "recorded",
                "Use plan for recorded tests or select a model for discovery.",
            ));
        }
        let fingerprint = skill.digest("instruction");
        if earlier.is_some_and(|d| d.skill != fingerprint) {
            return Err(Problem::invalid(
                "skill",
                "A follow-up needs the exact skill used by the earlier draft.",
            ));
        }
        let previous = earlier.map(|d| d.id);
        let covered = earlier
            .into_iter()
            .flat_map(Discovery::selected)
            .filter(|row| row.test.is_some())
            .map(|row| &row.idea)
            .collect::<Vec<_>>();
        let id = store::digest(&(
            "discovery/v3",
            fingerprint,
            count,
            previous,
            covered,
            choice.identity(),
            instructions(previous.is_some())?,
            max_requests(count),
        ))?;
        Ok(Self {
            choice,
            count,
            previous,
            id,
        })
    }

    pub fn summary(&self, skill: &Snapshot) -> Result<String> {
        if self.choice == Choice::Apple {
            return preview(skill, self.count, self.previous);
        }
        let prior = if self.previous.is_some() {
            " and prior draft titles"
        } else {
            ""
        };
        Ok(format!(
            "{} · {} {}\n{}\n\nShare this reviewed skill{}, proposals and test material with {}.\n{}, then up to {} generation requests. Quota may be used.\nApprove only if your plan covers this work and extra billing is disabled. No evaluation will start.",
            self.choice.label(),
            self.count,
            if self.count == 1 { "test" } else { "tests" },
            self.choice.details(),
            prior,
            self.choice.identity(),
            if self.choice == Choice::Both {
                "Two account checks"
            } else {
                "One account check"
            },
            max_requests(self.count)
        ))
    }
}

pub(super) fn instructions(follow_up: bool) -> Result<Digest> {
    Ok(Digest::document(
        store::encode(&(
            REVIEW,
            follow_up.then_some(FOLLOW_UP),
            ROLES,
            AUTHOR,
            LOCAL_AUTHOR,
            AUDIT,
            LOCAL_AUDIT,
            "ranking-v2",
            provider::instructions(),
            Digest::text(include_str!("choice.rs")),
            Digest::text(include_str!("../discovery.rs")),
        ))?
        .as_bytes(),
    ))
}
