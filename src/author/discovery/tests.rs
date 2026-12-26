use super::*;
use serde_json::json;

struct Home(std::path::PathBuf);
impl Drop for Home {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.0).unwrap();
    }
}

fn fixture() -> (Home, Store) {
    let home = Home(
        std::env::temp_dir()
            .canonicalize()
            .unwrap()
            .join(ActivityId::new().unwrap().to_string()),
    );
    let db = Store::open(&home.0).unwrap();
    (home, db)
}

fn idea(title: &str, impact: u8, frequency: u8) -> Idea {
    Idea {
        line: 1,
        quote: "Keep order".into(),
        title: title.into(),
        failure: format!("Miss {title}"),
        risk: "User loses work".into(),
        impact,
        frequency,
    }
}

#[test]
fn repeated_votes_and_renamed_duplicates_do_not_inflate_rank() {
    let mut renamed = idea("Branch restoration", 3, 1);
    renamed.failure = "Miss archival deletion 200".into();
    let reviews = BTreeMap::from([
        (
            "A".into(),
            vec![
                idea("Archival deletion 1", 4, 1),
                idea("Deletion of archival 2", 4, 1),
                idea("Formatting", 1, 5),
            ],
        ),
        ("B".into(), vec![renamed, idea("Refund", 4, 3)]),
    ]);
    let ranked = rank(&reviews, &[]);
    assert_eq!(ranked.len(), 3);
    assert_eq!(ranked[0].reviewers.len(), 2);
    assert_eq!(ranked[0].priority, 23);
    assert_eq!(ranked[1].idea.title, "Refund");
    assert_eq!(ranked[2].priority, 10);
    assert_eq!(rank(&reviews, &ranked[..1]).len(), 2);
}

fn fake(policy: &str, prompt: &str, draft: bool, _: &AtomicBool) -> Result<Vec<u8>> {
    if draft {
        assert_eq!(policy, AUTHOR);
        let title = prompt
            .lines()
            .next()
            .unwrap()
            .strip_prefix("Behavior to test: ")
            .unwrap();
        return Ok(serde_json::to_vec(&json!({
            "setup":"Two edits at revision 3. A third edit at revision 4 supersedes both.",
            "task":format!("Handle {title}"), "expected":"Use revision 4",
            "checks":["Latest wins","Reject equal winners","Preserve order"],
            "counterexample":"Stopping on the earlier tie loses the newest edit."
        }))
        .unwrap());
    }
    assert!(policy.starts_with(REVIEW));
    assert!(
        !prompt.contains("User loses work"),
        "reviewers must work independently"
    );
    let (name, _) = ROLES
        .iter()
        .find(|(_, lens)| prompt.contains(lens))
        .unwrap();
    let subject = if prompt.contains("Handle refunds") {
        "Refunds"
    } else {
        "Ordering"
    };
    let mut bad = idea("Line outside the skill", 5, 5);
    bad.line = 99;
    let mut ideas = vec![idea(subject, 5, 4), idea(name, 2, 1), bad];
    if policy.contains(FOLLOW_UP) {
        assert!(prompt.contains("Previous titles"));
        ideas.push(idea("Omitted field", 4, 1));
    }
    for i in &mut ideas {
        if i.line != 99 {
            i.quote = prompt.lines().nth(1).unwrap().into();
        } else {
            i.quote = "Absent quotation".into()
        }
    }
    Ok(serde_json::to_vec(&Review { ideas }).unwrap())
}

#[test]
fn distinct_skills_rerank_in_independent_contexts_and_reopen_without_a_trial() {
    let (home, db) = fixture();
    let code = Snapshot::paste("Keep order".as_bytes()).unwrap();
    let writing = Snapshot::paste("Handle refunds".as_bytes()).unwrap();
    let stop = AtomicBool::new(false);
    let a = db.draft_tests(&code, 2, None, &stop, |_| {}, fake).unwrap();
    let b = db
        .draft_tests(&writing, 10, None, &stop, |_| {}, fake)
        .unwrap();
    assert_ne!(a.skill, b.skill);
    assert_eq!(a.completed(), 2);
    assert_eq!(a.ranked[0].idea.title, "Ordering");
    assert_eq!(a.ranked[0].reviewers.len(), 3);
    assert_eq!(b.completed(), 6, "do not pad with unrelated cases");
    assert!(b.ranked[0].test.as_ref().unwrap().task.contains("Refunds"));
    let unrelated = db.draft_tests(
        &writing,
        2,
        Some(a.id),
        &stop,
        |_| panic!("unexpected dispatch"),
        fake,
    );
    assert_eq!(unrelated.err().unwrap().code, "skill");
    let c = db
        .draft_tests(&code, 2, Some(a.id), &stop, |_| {}, fake)
        .unwrap();
    assert_eq!(c.ranked[0].idea.title, "Omitted field");
    assert_ne!(c.instructions, a.instructions);
    assert_eq!(c.previous, Some(a.id));
    drop(db);
    let mut db = Store::open(&home.0).unwrap();
    assert_eq!(db.discoveries().unwrap(), [c.id, b.id, a.id]);
    let saved = db.discovery(a.id).unwrap();
    assert_eq!(store::encode(&a).unwrap(), store::encode(&saved).unwrap());
    assert!(db.history().unwrap().is_empty());
    assert!(db.draft_progress().unwrap().is_empty());
    assert!(
        db.plan_authored(
            a.id,
            crate::draft::Conditions::Skill,
            crate::policy::Settings::default()
        )
        .is_err()
    );
}

#[test]
fn interrupt_keeps_completed_work_and_blocks_the_next_call() {
    let (_home, db) = fixture();
    let skill = Snapshot::paste("Use the simplest fix".as_bytes()).unwrap();
    let stop = AtomicBool::new(false);
    let r = db.draft_tests(
        &skill,
        3,
        None,
        &stop,
        |i| {
            if i == REVIEW_LIMIT + 1 {
                stop.store(true, Ordering::Release)
            }
        },
        fake,
    );
    assert_eq!(r.err().unwrap().code, "cancelled");
    let id = db.discoveries().unwrap()[0];
    assert_eq!(db.discovery(id).unwrap().completed(), 1);
    db.db
        .execute("UPDATE skill_reviews SET body='{}'", [])
        .unwrap();
    assert!(db.discovery(id).is_err());
}

#[test]
fn invalid_responses_never_become_drafts() {
    let (_home, db) = fixture();
    let skill = Snapshot::paste("Use less code".as_bytes()).unwrap();
    assert!(preview(&skill, 0, None).is_err());
    assert!(preview(&skill, 13, None).is_err());
    for generate in [
        (|_, _, _, _| Ok(br#"{"ideas":[],"ideas":[]}"#.to_vec())) as Generate,
        |_, _, _, _| Ok(br#"{"ideas":[]}"#.to_vec()),
        |_, _, _, _| {
            Ok(br#"{"ideas":[{"line":1,"quote":"Use less code","title":"Check","failure":"bad","risk":"api_key=synthetic","impact":1,"frequency":1}]}"#.to_vec())
        },
        |_, _, _, _| Err(Problem::failed("Model offline.")),
    ] {
        assert!(
            db.draft_tests(&skill, 1, None, &AtomicBool::new(false), |_| {}, generate)
                .is_err()
        )
    }
    assert!(db.discoveries().unwrap().is_empty());
}

#[test]
fn cite_the_actual_rule_instead_of_the_number_in_markdown() {
    let mut proposal = idea("Scope", 3, 3);
    let lines = ["---", "name: demo", "---", "1. Keep order even on failure"];
    assert!(locate(&mut proposal, &lines));
    assert_eq!(proposal.line, 4);
    proposal.quote = "Invented rule".into();
    assert!(!locate(&mut proposal, &lines));
}

#[test]
fn a_rejected_response_never_leaks_or_blocks_other_independent_drafts() {
    let (_home, db) = fixture();
    let skill = Snapshot::paste("Keep order".as_bytes()).unwrap();
    let d=db.draft_tests(&skill,2,None,&AtomicBool::new(false),|_|{},|policy,prompt,draft,stop|{
        if draft && prompt.starts_with("Behavior to test: Ordering") {
            return Ok(br#"{"setup":"api_key=synthetic","task":"replace","expected":"x","checks":["a","b","c"],"counterexample":"other"}"#.to_vec())
        }
        fake(policy,prompt,draft,stop)
    }).unwrap();
    let reopened = db.discovery(d.id).unwrap();
    assert_eq!(reopened.completed(), 1);
    assert!(reopened.ranked[0].issue.is_some());
    assert!(reopened.ranked[1].test.is_some());
    assert!(!store::encode(&reopened).unwrap().contains("synthetic"));
}

#[test]
fn reviewers_can_describe_one_distinctive_rule_in_different_words() {
    let mut a = idea("Unnecessary implementation", 4, 4);
    let mut b = idea("Unneeded feature", 4, 5);
    a.quote = "Use YAGNI.".into();
    b.quote = a.quote.clone();
    let sets = BTreeMap::from([
        ("A".into(), vec![a, idea("Write actively", 2, 1)]),
        ("B".into(), vec![b]),
    ]);
    let rows = rank(&sets, &[]);
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0].reviewers.len(), 2);
}

#[test]
fn wrapped_rules_prefer_the_body_over_a_repeated_title() {
    let lines = [
        "---",
        "description: Keep order",
        "---",
        "# Keep order",
        "Always keep",
        "order even across pages.",
    ];
    let mut proposal = idea("Order", 3, 3);
    assert!(locate(&mut proposal, &lines));
    assert_eq!(proposal.line, 5);
}

#[test]
fn replacement_reviewer_sees_coverage_even_after_a_malformed_third_review() {
    let (_home, db) = fixture();
    let skill = Snapshot::paste(b"Keep order\nKeep units".as_slice()).unwrap();
    let d = db
        .draft_tests(
            &skill,
            1,
            None,
            &AtomicBool::new(false),
            |_| {},
            |policy, prompt, draft, stop| {
                if !draft && prompt.contains(ROLES[2].1) {
                    return Err(invalid());
                }
                if !draft && prompt.contains(ROLES[3].1) {
                    assert!(prompt.contains("Already covered"));
                    assert!(prompt.contains("Ordering"));
                }
                fake(policy, prompt, draft, stop)
            },
        )
        .unwrap();
    assert_eq!(d.reviews.len(), 3);
    assert!(d.reviews.contains_key("Gaps"));
    let lines = ["Keep order", "Keep units"];
    let focus = focus(&lines, 0, &[], d.selected());
    assert!(focus.contains("Keep units"));
    assert!(!focus.contains("Keep order"));
}

#[test]
fn flag_invented_test_values_without_rejecting_calculations() {
    let mut t = Test {
        setup: "Sensor 42 reports 12.5".into(),
        task: "Read sensor 42".into(),
        expected: "12.5".into(),
        checks: [
            "Return 12.5".into(),
            "Use sensor 42".into(),
            "Keep units".into(),
        ],
        counterexample: "Always return 0".into(),
    };
    assert!(t.review_note().is_none());
    t.checks[0] = "Use sensor 2".into();
    assert!(t.review_note().is_some());
}

#[test]
fn a_failed_generation_leaves_other_tests_available() {
    let (_home, db) = fixture();
    let skill = Snapshot::paste(b"Keep order".as_slice()).unwrap();
    let d = db
        .draft_tests(
            &skill,
            2,
            None,
            &AtomicBool::new(false),
            |_| {},
            |policy, prompt, draft, stop| {
                if draft && prompt.starts_with("Behavior to test: Ordering") {
                    return Err(Problem::invalid("generation", "No reply."));
                }
                fake(policy, prompt, draft, stop)
            },
        )
        .unwrap();
    assert_eq!(d.ranked[0].issue.as_deref(), Some("No reply."));
    assert!(d.ranked[1].test.is_some());
}
