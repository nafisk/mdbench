//! Skill-specific authoring is private, unverified work. It cannot create a run.
use super::*;
use crate::{
    identity::ActivityId,
    input::Snapshot,
    report::{Problem, Result, Status},
    store::Store,
};
use serde::de::DeserializeOwned;
use std::sync::atomic::{AtomicBool, Ordering};

mod choice;
mod provider;
pub mod scoring;
pub use choice::{Choice, Plan};
pub use provider::{connected, installed, require_clients};
mod model;
pub use model::ENABLED;

const REVIEW: &str = include_str!("../../policies/skill-review.md");
const LOCAL_AUDIT: &str = include_str!("../../policies/local-review.md");
const AUDIT: &str = include_str!("../../policies/test-review.md");
const AUTHOR: &str = include_str!("../../policies/test-drafting.md");
const LOCAL_AUTHOR: &str = include_str!("../../policies/local-drafting.md");
const FOLLOW_UP: &str = include_str!("../../policies/next-review.md");
const INITIAL: usize = 3;
pub const REVIEW_LIMIT: usize = 5;

pub fn max_requests(count: usize) -> usize {
    // One draft and one independent review per test.
    REVIEW_LIMIT + 2 * count
}

const ROLES: [(&str, &str); REVIEW_LIMIT] = [
    (
        "Core tasks",
        "Focus on the most common work and the central promise. Favor the first section.",
    ),
    (
        "Boundaries",
        "Focus on the middle of the skill. Seek ambiguous inputs, conflicting constraints and boundary conditions.",
    ),
    (
        "Regressions",
        "Focus on the final instructions. Find shortcuts that break an existing guarantee or lose data.",
    ),
    (
        "Gaps",
        "Identify overlooked decisions and preserve behaviors the main task can break.",
    ),
    (
        "Tradeoffs",
        "Test competing constraints. Focus on concrete outcomes an easy solution misses.",
    ),
];
const MODEL: &str = "Apple SystemLanguageModel.default (on device)";
pub const MAX_TESTS: usize = 12;

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Idea {
    #[serde(default)]
    pub line: usize,
    pub quote: String,
    pub title: String,
    pub failure: String,
    pub risk: String,
    pub impact: u8,
    pub frequency: u8,
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Review {
    ideas: Vec<Idea>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Test {
    pub setup: String,
    pub task: String,
    pub expected: String,
    pub checks: [String; 3],
    pub counterexample: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub alternative: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub second_mistake: String,
}

impl Test {
    /// A calculated value can be valid. Flag it for inspection without grading it.
    pub fn review_note(&self) -> Option<&'static str> {
        fn numbers(text: &str) -> impl Iterator<Item = &str> {
            text.split(|c: char| !c.is_ascii_digit())
                .filter(|n| !n.is_empty())
        }
        let supplied = numbers(&self.setup)
            .chain(numbers(&self.task))
            .collect::<BTreeSet<_>>();
        self.checks
            .iter()
            .filter(|s| !s.starts_with('-'))
            .chain([&self.expected, &self.alternative])
            .flat_map(|text| numbers(text))
            .any(|n| !supplied.contains(n))
            .then_some("Check the numbers. The proposed answer or checks use values absent from the task and setup.")
    }
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Audit {
    pub needs_revision: bool,
    pub reason: String,
}

#[derive(Serialize, Deserialize)]
pub struct Ranked {
    pub idea: Idea,
    pub reviewers: BTreeSet<String>,
    pub priority: u8,
    pub test: Option<Test>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub audit: Option<Audit>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub issue: Option<String>,
}

#[derive(Serialize, Deserialize)]
pub struct Discovery {
    pub id: ActivityId,
    pub skill: Digest,
    pub previous: Option<ActivityId>,
    pub requested: usize,
    pub model: String,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub models: BTreeMap<String, String>,
    pub instructions: Digest,
    pub reviews: BTreeMap<String, Vec<Idea>>,
    pub ranked: Vec<Ranked>,
}

impl Discovery {
    pub fn selected(&self) -> &[Ranked] {
        &self.ranked[..self.requested.min(self.ranked.len())]
    }
    pub fn completed(&self) -> usize {
        self.selected()
            .iter()
            .filter(|row| row.test.is_some())
            .count()
    }
}

fn tokens(text: &str) -> BTreeSet<String> {
    text.nfkc()
        .flat_map(char::to_lowercase)
        .collect::<String>()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|s| s.chars().any(char::is_alphabetic))
        .filter(|s| {
            !matches!(
                *s,
                "the" | "a" | "an" | "of" | "and" | "to" | "for" | "in" | "with" | "test"
            )
        })
        .map(String::from)
        .collect()
}

fn overlaps(a: &Idea, b: &Idea) -> bool {
    let (x, y) = (tokens(&a.title), tokens(&b.title));
    if !x.is_empty() && x == y {
        return true;
    }
    let (x, y) = (tokens(&a.failure), tokens(&b.failure));
    !x.is_empty()
        && (x == y
            || (a.line == b.line && x.intersection(&y).count() * 4 >= 3 * x.union(&y).count()))
}

fn rank(reviews: &BTreeMap<String, Vec<Idea>>, previous: &[Ranked]) -> Vec<Ranked> {
    let mut rows: Vec<Ranked> = Vec::new();
    // Different descriptions of the same quoted rule get a single slot.
    // If every idea cites one short skill, distinguish the failures instead.
    let rules = reviews
        .values()
        .flatten()
        .map(|i| tokens(&i.quote))
        .collect::<BTreeSet<_>>();
    let same = |a: &Idea, b: &Idea| {
        let key = tokens(&a.quote);
        overlaps(a, b) || (rules.len() > 1 && key.len() >= 2 && key == tokens(&b.quote))
    };
    // One proposal can link two existing groups. Keep all members until
    // grouping is finished so a change in reviewer order cannot split them.
    let mut groups: Vec<Vec<(&String, &Idea)>> = Vec::new();
    for (role, ideas) in reviews {
        for idea in ideas {
            let mut group = vec![(role, idea)];
            for linked in groups.extract_if(.., |g| g.iter().any(|(_, other)| same(idea, other))) {
                group.extend(linked);
            }
            groups.push(group);
        }
    }
    let base = |idea: &Idea| 5 * idea.impact + idea.frequency;
    for group in groups {
        if group
            .iter()
            .any(|(_, idea)| previous.iter().any(|old| same(idea, &old.idea)))
        {
            continue;
        }
        let idea = group
            .iter()
            .map(|&(_, i)| i)
            .min_by_key(|&i| {
                (
                    std::cmp::Reverse(base(i)),
                    normalized(&i.title),
                    &i.title,
                    &i.quote,
                    &i.failure,
                    &i.risk,
                )
            })
            .expect("each group starts with a proposal");
        let reviewers: BTreeSet<_> = group.into_iter().map(|(r, _)| r.clone()).collect();
        rows.push(Ranked {
            idea: idea.clone(),
            priority: base(idea) + 2 * (reviewers.len() as u8 - 1),
            reviewers,
            test: None,
            audit: None,
            issue: None,
        });
    }
    rows.sort_by_key(|r| {
        (
            std::cmp::Reverse(r.priority),
            std::cmp::Reverse(r.idea.impact),
            normalized(&r.idea.title),
            r.idea.title.clone(),
        )
    });
    rows
}

fn cancelled() -> Problem {
    Problem {
        code: "cancelled",
        message: "Stopped drafting. History keeps any completed steps.".into(),
        status: Status::Cancelled,
    }
}
fn invalid() -> Problem {
    Problem::invalid(
        "proposal",
        "The model returned an incomplete or invalid draft. No evaluation started.",
    )
}

#[derive(Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
enum Stage {
    Review,
    Draft,
    Audit,
    Answer,
}

#[cfg(test)]
type Generate = fn(&str, &str, Stage, &AtomicBool) -> Result<Vec<u8>>;

fn ask<T: Serialize + DeserializeOwned>(
    generate: impl FnOnce(&str, &str, Stage, &AtomicBool) -> Result<Vec<u8>>,
    policy: &str,
    prompt: &str,
    stage: Stage,
    stop: &AtomicBool,
) -> Result<T> {
    if stop.load(Ordering::Acquire) {
        return Err(cancelled());
    }
    input::check_text(prompt)?;
    let bytes = generate(policy, prompt, stage, stop)?;
    if stop.load(Ordering::Acquire) {
        return Err(cancelled());
    }
    let raw = std::str::from_utf8(&bytes).map_err(|_| invalid())?;
    if !crate::evidence::structured::unique(raw) {
        return Err(invalid());
    }
    let response: T = serde_json::from_str(raw).map_err(|_| invalid())?;
    store::encode(&response).map_err(|_| invalid())?;
    Ok(response)
}

fn filled(s: &str) -> bool {
    !s.trim().is_empty() && s.len() <= 8192
}
fn scope(skill: &Snapshot, count: usize) -> Result<()> {
    if !(1..=MAX_TESTS).contains(&count) {
        return Err(Problem::invalid("count", "Choose 1 to 12 skill tests."));
    }
    if !skill.files().is_empty() || skill.markdown().trim().is_empty() {
        return Err(Problem::invalid(
            "skill",
            "Choose one nonempty Markdown skill.",
        ));
    }
    input::check_text(skill.markdown())?;
    Ok(())
}

// Resolve quotations against the captured bytes. A model-supplied number
// could instead refer to a Markdown list or a line in the system prompt.
fn locate(idea: &mut Idea, lines: &[&str]) -> bool {
    let quote = idea.quote.trim().trim_matches(['"', '\'', '`']);
    let words = |s: &str| s.split_whitespace().collect::<Vec<_>>().join(" ");
    let key = words(quote).to_ascii_lowercase();
    if key.chars().filter(|c| c.is_alphanumeric()).count() < 4 {
        return false;
    }
    let body = if lines.first().is_some_and(|s| s.trim() == "---") {
        lines
            .iter()
            .skip(1)
            .position(|s| matches!(s.trim(), "---" | "..."))
            .map_or(0, |n| n + 2)
    } else {
        0
    };
    let mut markdown = String::new();
    let mut offsets = Vec::new();
    for (n, line) in lines.iter().enumerate().skip(body) {
        if line.trim_start().starts_with('#') || line.trim().is_empty() {
            markdown.push('\n');
            continue;
        }
        offsets.push((markdown.len(), n + 1));
        markdown.push_str(&words(line));
        markdown.push(' ');
    }
    // ASCII case folding keeps byte offsets valid. Give the auditor the
    // source spelling, including spaces between words on wrapped lines.
    let word = |c: char| c.is_alphanumeric() || c == '_';
    let folded = markdown.to_ascii_lowercase();
    let Some((start, _)) = folded.match_indices(&key).find(|&(pos, _)| {
        let left = &markdown[..pos];
        let right = &markdown[pos + key.len()..];
        !(key.starts_with(word) && left.ends_with(word)
            || key.ends_with(word) && right.starts_with(word))
    }) else {
        return false;
    };
    let Some((_, line)) = offsets.iter().rev().find(|(offset, _)| *offset <= start) else {
        return false;
    };
    idea.quote = markdown[start..start + key.len()].to_owned();
    idea.line = *line;
    true
}

// All reviewers see the complete file. Give each a different starting point
// so a long list near the top cannot crowd out the instructions at the end.
fn focus(lines: &[&str], index: usize, covered: &[Ranked], previous: &[Ranked]) -> String {
    let mut rules: Vec<_> = lines
        .iter()
        .enumerate()
        .filter(|(n, s)| {
            let line = s.trim();
            !line.starts_with(['#', '`'])
                && !line.starts_with("name:")
                && !line.starts_with("description:")
                && !line.ends_with(':')
                && line.chars().filter(|c| c.is_alphanumeric()).count() >= 5
                && line.len() <= 350
                && !covered.iter().chain(previous).any(|r| r.idea.line == n + 1)
        })
        .map(|(_, line)| line.trim())
        .collect();
    if rules.is_empty() {
        return String::new();
    }
    let start = if index < INITIAL {
        rules.len() * index / INITIAL
    } else {
        rules.len() * (index - INITIAL) / 2
    };
    rules.rotate_left(start);
    let examples = rules.into_iter().take(5).collect::<Vec<_>>().join("\n");
    format!(
        "\nFocus on different rules from this list. Copy exact quotes from the source.\n{examples}"
    )
}

pub fn preview(skill: &Snapshot, count: usize, previous: Option<ActivityId>) -> Result<String> {
    scope(skill, count)?;
    let prior = previous
        .map(|id| format!("\nPrior draft titles from {id}"))
        .unwrap_or_default();
    Ok(format!(
        "Read the reviewed skill in three fresh Apple on-device sessions. Check gaps with up to two more. Rank, draft and independently review up to {count} tests.{prior}\n\nUp to {} local requests · $0\nNo tools, cloud or evaluation\nPrivate drafts need validation.",
        max_requests(count)
    ))
}

impl Store {
    fn save_discovery(&self, draft: &Discovery) -> Result<()> {
        let body = store::encode(draft)?;
        let tx = self.immediate()?;
        tx.execute("INSERT INTO skill_reviews VALUES(?1,?2,?3) ON CONFLICT(id) DO UPDATE SET body=excluded.body,digest=excluded.digest",
            rusqlite::params![draft.id.to_string(),body,Digest::document(body.as_bytes()).to_string()])?;
        tx.commit()?;
        Ok(())
    }
    pub fn discovery(&self, id: ActivityId) -> Result<Discovery> {
        let (body, digest): (String, String) = self.db.query_row(
            "SELECT body,digest FROM skill_reviews WHERE id=?1",
            [id.to_string()],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )?;
        let d: Discovery = store::decode(&body)?;
        if d.id != id || Digest::document(body.as_bytes()).to_string() != digest {
            return Err(store::Error::Corrupt.into());
        }
        Ok(d)
    }
    pub fn discoveries(&self) -> Result<Vec<ActivityId>> {
        if self.schema()? < 27 {
            return Ok(Vec::new());
        }
        let mut q = self
            .db
            .prepare("SELECT id FROM skill_reviews ORDER BY rowid DESC")?;
        q.query_map([], |r| r.get::<_, String>(0))?
            .map(|s| s?.parse().map_err(|_| store::Error::Corrupt.into()))
            .collect()
    }
    pub fn discover(
        &self,
        skill: &Snapshot,
        plan: Plan,
        stop: &AtomicBool,
        progress: impl Fn(usize),
    ) -> Result<Discovery> {
        if crate::policy::grant::untrusted_job() {
            return Err(Problem::invalid(
                "restricted_job",
                "Use a trusted local session.",
            ));
        }
        if Plan::new(skill, plan.count, plan.previous, plan.choice)?.id != plan.id {
            return Err(Problem::invalid(
                "approval",
                "The authoring request changed. Review it again.",
            ));
        }
        self.produce(
            skill,
            plan,
            stop,
            progress,
            provider::preflight,
            provider::generate,
        )
    }

    #[cfg(test)]
    fn draft_tests(
        &self,
        skill: &Snapshot,
        count: usize,
        previous: Option<ActivityId>,
        stop: &AtomicBool,
        progress: impl Fn(usize),
        generate: Generate,
    ) -> Result<Discovery> {
        self.produce(
            skill,
            Plan::new(skill, count, previous, Choice::Apple)?,
            stop,
            progress,
            |_, _| Ok(()),
            |_, p, s, k, flag| generate(p, s, k, flag),
        )
    }

    fn produce(
        &self,
        skill: &Snapshot,
        plan: Plan,
        stop: &AtomicBool,
        progress: impl Fn(usize),
        preflight: impl FnOnce(Choice, &AtomicBool) -> Result<()>,
        generate: impl Fn(Choice, &str, &str, Stage, &AtomicBool) -> Result<Vec<u8>>,
    ) -> Result<Discovery> {
        let Plan {
            choice,
            count,
            previous,
            ..
        } = plan;
        if self.read_only() {
            return Err(store::Error::ReadOnly.into());
        }
        let earlier = previous.map(|id| self.discovery(id)).transpose()?;
        if earlier
            .as_ref()
            .is_some_and(|d| d.skill != skill.digest("instruction"))
        {
            return Err(Problem::invalid(
                "skill",
                "A follow-up needs the exact skill used by the earlier draft.",
            ));
        }
        preflight(choice, stop)?;
        let completed: Vec<_> = earlier
            .into_iter()
            .flat_map(|d| d.ranked.into_iter().take(d.requested))
            .filter(|row| row.test.is_some())
            .collect();
        let prior = completed.as_slice();
        let mut policy = REVIEW.to_owned();
        let mut prompt = format!(
            "Skill to analyze\n{}\n\nGive five different tests from the perspective assigned below.",
            skill.markdown()
        );
        if previous.is_some() {
            policy.push_str(FOLLOW_UP);
            let titles = prior.iter().map(|r| &r.idea.title).collect::<Vec<_>>();
            prompt.push_str(&format!("\nPrevious titles\n{}", store::encode(&titles)?))
        }
        let mut d = Discovery {
            id: ActivityId::new().map_err(|_| store::Error::Io)?,
            skill: skill.digest("instruction"),
            previous,
            requested: count,
            model: choice.identity().into(),
            models: BTreeMap::from([
                (
                    "Test writer".into(),
                    choice.route(Stage::Draft, 0).identity().into(),
                ),
                (
                    "Independent review".into(),
                    choice.route(Stage::Audit, 0).identity().into(),
                ),
            ]),
            instructions: choice::instructions(previous.is_some())?,
            reviews: BTreeMap::new(),
            ranked: Vec::new(),
        };
        let route = |index| {
            let generate = &generate;
            move |policy: &str, prompt: &str, stage, stop: &AtomicBool| {
                generate(choice.route(stage, index), policy, prompt, stage, stop)
            }
        };
        let lines = skill.markdown().lines().collect::<Vec<_>>();
        let mut reviews_attempted = 0;
        for (index, (name, lens)) in ROLES.iter().enumerate() {
            let mut request = format!("{prompt}\n{lens}");
            if index >= INITIAL {
                if d.ranked.len() >= count && d.reviews.len() >= INITIAL {
                    break;
                }
                let covered = d.ranked.iter().map(|r| &r.idea.title).collect::<Vec<_>>();
                request.push_str(&format!(
                    "\nAlready covered, avoid repeating these topics\n{}",
                    store::encode(&covered)?
                ));
            }
            request.push_str(&focus(&lines, index, &d.ranked, prior));
            progress(index);
            reviews_attempted += 1;
            let review = match ask::<Review>(route(index), &policy, &request, Stage::Review, stop) {
                Ok(review) if review.ideas.len() <= 5 => review,
                Ok(_) => Review { ideas: vec![] },
                Err(e)
                    if choice == Choice::Apple
                        && e.code == "generation"
                        && index >= INITIAL
                        && d.reviews.len() >= INITIAL =>
                {
                    continue;
                }
                Err(e) if e.code == "proposal" => Review { ideas: vec![] },
                Err(e) => return Err(e),
            };
            let ideas: Vec<_> = review
                .ideas
                .into_iter()
                .filter_map(|mut i| locate(&mut i, &lines).then_some(i))
                .filter(|i| {
                    filled(&i.quote)
                        && filled(&i.title)
                        && !tokens(&i.title).is_empty()
                        && filled(&i.failure)
                        && filled(&i.risk)
                        && (1..=5).contains(&i.impact)
                        && (1..=5).contains(&i.frequency)
                })
                .collect();
            if !ideas.is_empty() {
                d.models.insert(
                    name.to_string(),
                    choice.route(Stage::Review, index).identity().into(),
                );
                d.reviews.insert(name.to_string(), ideas);
            }
            if index + 1 >= INITIAL {
                d.ranked = rank(&d.reviews, prior);
            }
            if d.reviews.is_empty() {
                continue;
            }

            self.save_discovery(&d)?;
        }
        if d.reviews.len() < INITIAL {
            return Err(Problem::invalid(
                "coverage",
                "Too few independent reviews cited real skill text. Inspect saved notes before retrying.",
            ));
        }
        if d.ranked.is_empty() {
            return Err(Problem::invalid(
                "overlap",
                "No distinct decisions remained. Inspect the saved proposals.",
            ));
        }
        // Only recycle unused calls inside the reviewed local request ceiling.
        let mut spare = max_requests(count) - reviews_attempted - 2 * d.selected().len();
        for i in 0..d.selected().len() {
            progress(REVIEW_LIMIT + 2 * i);
            let idea = &d.ranked[i].idea;
            let request = format!(
                "Behavior to test: {}\nTypical error: {}\nConsequence: {}\nRelevant rule: {}\n\nSkill for context only\n{}\n\nDesign an original practical exercise testing the chosen behavior in this skill's domain. Include the full starting material.",
                idea.title,
                idea.failure,
                idea.risk,
                idea.quote,
                skill.markdown()
            );
            let writer = if choice == Choice::Apple {
                LOCAL_AUTHOR
            } else {
                AUTHOR
            };
            let write = || ask::<Test>(route(i), writer, &request, Stage::Draft, stop);
            let draft = match write() {
                Err(e) if choice == Choice::Apple && spare > 0 && e.code == "generation" => {
                    spare -= 1;
                    write()
                }
                result => result,
            };
            let result = draft.and_then(|test| {
                if test.alternative.len() > 8192
                    || test.second_mistake.len() > 8192
                    || ![
                        &test.task,
                        &test.setup,
                        &test.expected,
                        &test.counterexample,
                    ]
                    .into_iter()
                    .chain(&test.checks)
                    .all(|s| filled(s))
                    || test
                        .checks
                        .iter()
                        .map(|s| normalized(s))
                        .collect::<BTreeSet<_>>()
                        .len()
                        != 3
                    || d.selected()
                        .iter()
                        .filter_map(|r| r.test.as_ref())
                        .any(|t| {
                            normalized(&t.task) == normalized(&test.task)
                                && normalized(&t.setup) == normalized(&test.setup)
                        })
                {
                    return Err(invalid());
                }
                Ok(test)
            });
            match result {
                Ok(test) => {
                    d.ranked[i].test = Some(test);
                    d.ranked[i].issue = Some("Independent review unfinished.".into());
                }
                Err(e) if matches!(e.code, "declined" | "generation") => {
                    d.ranked[i].issue = Some(e.message)
                }
                Err(e) if e.code == "proposal" => {
                    d.ranked[i].issue = Some("Rejected response. Review the proposal.".into())
                }
                Err(e) => return Err(e),
            }
            self.save_discovery(&d)?;
            let Some(test) = &d.ranked[i].test else {
                spare += 1;
                continue;
            };
            progress(REVIEW_LIMIT + 2 * i + 1);
            let rule = &d.ranked[i].idea.quote;
            // The local writer derives both mistakes and the alternate row order
            // from the same two values. Check those values without presenting decoys.
            let (policy, request) = if choice == Choice::Apple {
                (
                    LOCAL_AUDIT,
                    serde_json::json!({"rule":rule,"test":{"setup":test.setup,"task":test.task,"expected":test.expected}}),
                )
            } else {
                (AUDIT, serde_json::json!({"rule":rule,"test":test}))
            };
            let result: Result<Audit> = ask(
                route(i),
                policy,
                &store::encode(&request)?,
                Stage::Audit,
                stop,
            );
            match result {
                Ok(a) if filled(&a.reason) => {
                    d.ranked[i].audit = Some(a);
                    d.ranked[i].issue = None;
                }
                Err(e) if !matches!(e.code, "declined" | "generation" | "proposal" | "context") => {
                    return Err(e);
                }
                _ => {
                    d.ranked[i].issue =
                        Some("Independent review unavailable. Check this draft manually.".into())
                }
            }
            self.save_discovery(&d)?;
        }
        Ok(d)
    }
}

#[cfg(test)]
mod tests;
