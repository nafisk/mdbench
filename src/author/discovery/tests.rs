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

fn fake(policy: &str, prompt: &str, draft: Stage, _: &AtomicBool) -> Result<Vec<u8>> {
    if draft == Stage::Audit {
        assert!(policy == AUDIT || policy == LOCAL_AUDIT);
        let view: serde_json::Value = serde_json::from_str(prompt).unwrap();
        assert_eq!(view.as_object().unwrap().len(), 2);
        assert!(view["rule"].is_string());
        if policy == LOCAL_AUDIT {
            assert_eq!(view["test"].as_object().unwrap().len(), 3);
            assert!(
                view["test"]["expected"].is_string()
                    && view["test"].get("counterexample").is_none()
            );
        } else {
            assert!(view["test"]["checks"].is_array());
        }
        return Ok(
            br#"{"needs_revision":true,"reason":"Include a concrete order example."}"#.to_vec(),
        );
    }
    if draft == Stage::Draft {
        assert!(policy == AUTHOR || policy == LOCAL_AUTHOR);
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
        |policy, prompt, stage, stop| {
            assert!(!stop.load(Ordering::Acquire), "dispatch after cancellation");
            fake(policy, prompt, stage, stop)
        },
    );
    assert_eq!(r.err().unwrap().code, "cancelled");
    let id = db.discoveries().unwrap()[0];
    assert_eq!(db.discovery(id).unwrap().completed(), 1);
    db.db
        .execute(
            "UPDATE skill_reviews SET digest=?1",
            [Digest::text("changed").to_string()],
        )
        .unwrap();
    assert!(db.discovery(id).is_err());
    db.db
        .execute(
            "UPDATE skill_reviews SET body='{}',digest=?1",
            [Digest::document(b"{}").to_string()],
        )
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
        if draft == Stage::Draft && prompt.starts_with("Behavior to test: Ordering") {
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
                if draft == Stage::Review && prompt.contains(ROLES[2].1) {
                    return Err(invalid());
                }
                if draft == Stage::Review && prompt.contains(ROLES[3].1) {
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
        alternative: String::new(),
        second_mistake: String::new(),
        checks: [
            "Return 12.5".into(),
            "Use sensor 42".into(),
            "Keep units".into(),
        ],
        counterexample: "Always return 0".into(),
    };
    assert!(t.review_note().is_none());
    t.checks[0] = "-sensor 99".into();
    assert!(
        t.review_note().is_none(),
        "a deliberate mistake is not a proposed fact"
    );
    t.alternative = "Sensor 2".into();
    assert!(t.review_note().is_some());
    t.alternative.clear();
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
                if draft == Stage::Draft && prompt.starts_with("Behavior to test: Ordering") {
                    return Err(Problem::invalid("generation", "No reply."));
                }
                fake(policy, prompt, draft, stop)
            },
        )
        .unwrap();
    assert_eq!(d.ranked[0].issue.as_deref(), Some("No reply."));
    assert!(d.ranked[1].test.is_some());
}

#[test]
fn an_audit_is_private_advice_and_an_invalid_review_is_never_accepted() {
    let (_home, db) = fixture();
    let skill = Snapshot::paste(b"Keep order".as_slice()).unwrap();
    let stop = AtomicBool::new(false);
    let draft = db
        .draft_tests(&skill, 1, None, &stop, |_| {}, fake)
        .unwrap();
    let reopened = db.discovery(draft.id).unwrap();
    let row = &reopened.selected()[0];
    assert!(row.audit.as_ref().unwrap().needs_revision);
    assert!(row.issue.is_none());
    let mut legacy = serde_json::to_value(&reopened).unwrap();
    legacy["ranked"][0].as_object_mut().unwrap().remove("audit");
    assert!(
        serde_json::from_value::<Discovery>(legacy)
            .unwrap()
            .selected()[0]
            .audit
            .is_none()
    );
    let bad = db
        .draft_tests(
            &skill,
            1,
            None,
            &stop,
            |_| {},
            |p, s, stage, flag| {
                if stage == Stage::Audit {
                    return Ok(
                        br#"{"needs_revision":false,"reason":"approved","score":100}"#.to_vec(),
                    );
                }
                fake(p, s, stage, flag)
            },
        )
        .unwrap();
    let row = &bad.selected()[0];
    assert!(row.test.is_some() && row.audit.is_none() && row.issue.is_some());
    assert!(db.history().unwrap().is_empty());
}

#[test]
fn saved_defaults_survive_restart_and_approvals_bind_scope() {
    let (home, db) = fixture();
    assert!(db.authoring_model().unwrap().is_none());
    if crate::policy::grant::untrusted_job() {
        assert!(db.set_authoring_model(Choice::Both).is_err());
        return;
    }
    db.set_authoring_model(Choice::Both).unwrap();
    drop(db);
    let db = Store::open(&home.0).unwrap();
    assert_eq!(db.authoring_model().unwrap(), Some(Choice::Both));
    let skill = Snapshot::paste(b"Keep order".as_slice()).unwrap();
    let scope = |choice, count| Plan::new(&skill, count, None, choice).unwrap().id;
    assert_ne!(scope(Choice::Astra, 1), scope(Choice::Neon, 1));
    assert_ne!(scope(Choice::Both, 1), scope(Choice::Both, 2));
    assert!(Plan::new(&skill, 1, None, Choice::Recorded).is_err());
    assert!(db.discoveries().unwrap().is_empty());
}

#[test]
fn a_combined_draft_records_each_models_actual_role() {
    let (_home, db) = fixture();
    let skill = Snapshot::paste(b"Keep order".as_slice()).unwrap();
    let plan = Plan::new(&skill, 2, None, Choice::Both).unwrap();
    let n = std::cell::Cell::new(0usize);
    let draft = db
        .produce(
            &skill,
            plan,
            &AtomicBool::new(false),
            |_| {},
            |m, _| {
                assert_eq!(m, Choice::Both);
                Ok(())
            },
            |m, p, s, stage, flag| {
                let i = n.get();
                n.set(i + 1);
                let want = match stage {
                    Stage::Review if i == 1 => Adapter::Antigravity,
                    Stage::Audit => Adapter::Antigravity,
                    _ => Adapter::Codex,
                };
                assert_eq!(m, want);
                fake(p, s, stage, flag)
            },
        )
        .unwrap();
    assert_eq!(n.get(), 7);
    let loaded = db.discovery(draft.id).unwrap();
    assert_eq!(loaded.models["Boundaries"], "gemini-4-neon-xhigh");
    assert_eq!(loaded.models["Test writer"], "gpt-6.3-astra");
    assert_eq!(loaded.models["Independent review"], "gemini-4-neon-xhigh");
    assert!(db.history().unwrap().is_empty());
}

#[test]
fn quotations_preserve_word_boundaries_and_the_source_spelling() {
    let mut proposal = idea("Download", 3, 2);
    let lines = [
        "The download is now here.",
        "Use the CacheKey for a preorder.",
    ];
    for text in ["The download is nowhere", "order", "Use the Cache Key"] {
        proposal.quote = text.into();
        assert!(!locate(&mut proposal, &lines), "{text}");
    }
    proposal.quote = "the cachekey".into();
    assert!(locate(&mut proposal, &lines));
    assert_eq!(proposal.quote, "the CacheKey");
    assert_eq!(proposal.line, 2);
    proposal.quote = "the release date".into();
    assert!(!locate(&mut proposal, &["the release", "", "date"]));
    assert!(locate(&mut proposal, &["the release", "   date"]));
    assert_eq!(proposal.quote, "the release date");
    assert_eq!(proposal.line, 1);
}

#[test]
fn a_bridge_between_two_proposals_groups_all_three_in_any_order() {
    let mut a = idea("Check date", 5, 5);
    a.quote = "Confirm the launch window".into();
    let mut bridge = idea("Check date", 2, 1);
    bridge.quote = "Read the manifest".into();
    let mut c = idea("Source precedence", 3, 2);
    c.quote = bridge.quote.clone();
    for sequence in [[&a, &bridge, &c], [&bridge, &c, &a], [&c, &a, &bridge]] {
        let reviews = BTreeMap::from([
            (
                "A".into(),
                vec![sequence[0].clone(), idea("Keep ties", 2, 3)],
            ),
            ("B".into(), vec![sequence[1].clone()]),
            ("C".into(), vec![sequence[2].clone()]),
        ]);
        let rows = rank(&reviews, &[]);
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].idea.quote, a.quote);
        assert_eq!(rows[0].priority, 34);
        assert_eq!(rows[0].reviewers.len(), 3);
        assert_eq!(rank(&reviews, &rows[..1]).len(), 1);
    }
}

#[test]
fn title_ties_keep_the_same_order_when_spacing_differs() {
    let a = idea("Now here", 3, 3);
    let b = idea("Nowhere", 3, 3);
    for pair in [vec![a.clone(), b.clone()], vec![b, a]] {
        let rows = rank(&BTreeMap::from([("A".into(), pair)]), &[]);
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].idea.title, "Now here");
    }
}

#[test]
fn follow_up_excludes_only_completed_tests() {
    let (_home, db) = fixture();
    let skill = Snapshot::paste(b"Keep order".as_slice()).unwrap();
    let stop = AtomicBool::new(false);
    let interrupted = db.draft_tests(
        &skill,
        3,
        None,
        &stop,
        |step| {
            if step == REVIEW_LIMIT + 2 {
                stop.store(true, Ordering::Release)
            }
        },
        fake,
    );
    assert_eq!(interrupted.err().unwrap().code, "cancelled");
    let id = db.discoveries().unwrap()[0];
    let earlier = db.discovery(id).unwrap();
    let next = db
        .draft_tests(
            &skill,
            3,
            Some(id),
            &AtomicBool::new(false),
            |_| {},
            |policy, prompt, stage, flag| {
                if stage == Stage::Review {
                    assert!(prompt.contains("Previous titles\n[\"Ordering\"]"));
                }
                fake(policy, prompt, stage, flag)
            },
        )
        .unwrap();
    assert_eq!(next.completed(), 3);
    assert!(next.ranked.iter().all(|r| r.idea.title != "Ordering"));
    assert!(
        next.ranked
            .iter()
            .any(|r| r.idea.title == earlier.selected()[1].idea.title)
    );
    assert_eq!(db.discovery(id).unwrap().completed(), 1);

    let approved = Plan::new(&skill, 3, Some(&earlier), Choice::Both).unwrap();
    let mut changed = earlier;
    changed.ranked[1].test = changed.ranked[0].test.take();
    db.save_discovery(&changed).unwrap();
    let result = db.produce(
        &skill,
        approved,
        &AtomicBool::new(false),
        |_| panic!("stale plan started"),
        |_, _| panic!("stale plan checked accounts"),
        |_, _, _, _, _| panic!("stale plan sent a request"),
    );
    assert_eq!(result.err().unwrap().code, "approval");
}

#[test]
fn an_oversized_review_uses_a_remaining_reviewer_slot() {
    let (_home, db) = fixture();
    let skill = Snapshot::paste(b"Keep order".as_slice()).unwrap();
    let draft = db
        .draft_tests(
            &skill,
            1,
            None,
            &AtomicBool::new(false),
            |_| {},
            |p, s, k, stop| {
                if k == Stage::Review && s.contains(ROLES[1].1) {
                    return Ok(serde_json::to_vec(&Review {
                        ideas: vec![idea("Too many", 5, 5); 6],
                    })
                    .unwrap());
                }
                fake(p, s, k, stop)
            },
        )
        .unwrap();
    assert_eq!(draft.reviews.len(), 3);
    assert!(!draft.reviews.contains_key(ROLES[1].0));
    assert!(draft.reviews.contains_key("Gaps"));
    assert_eq!(draft.completed(), 1);
}

#[test]
fn reviewed_checks_score_only_approved_text_and_preserve_zeroes_and_gaps() {
    use scoring::{Candidate, Evaluation, Sheet};
    let (home, db) = fixture();
    let skill = Snapshot::paste("Keep order".as_bytes()).unwrap();
    let stop = AtomicBool::new(false);
    let draft = db
        .draft_tests(&skill, 3, None, &stop, |_| {}, fake)
        .unwrap();
    let plan = |db: &Store| {
        Evaluation::prepare(
            &draft,
            &db.workbook(&draft).unwrap(),
            None,
            Candidate::Supplied([(1, "A B".into()), (2, "C".into()), (3, "A B".into())].into()),
        )
    };
    for n in 1..=3 {
        let mut sheet = Sheet::from_test(draft.selected()[n - 1].test.as_ref().unwrap());
        sheet.checks = ["+A".into(), "+B".into(), "-C".into()];
        sheet.accepted = ["A B".into(), "Results A B".into()];
        sheet.rejected = ["A C".into(), "B".into()];
        assert!(plan(&db).is_err());
        let approved = db.check_sheet(&draft, n, &sheet, None).unwrap();
        db.check_sheet(&draft, n, &sheet, Some(approved)).unwrap();
    }
    let run = plan(&db).unwrap();
    let id = run.approval();
    let report = db
        .evaluate(run, id, &stop, |n| {
            if n == 2 {
                stop.store(true, Ordering::Relaxed)
            }
        })
        .unwrap();
    assert_eq!(report.trials[1].findings, Some([false; 3]));
    assert_eq!(report.trials[2].findings, None);
    assert_eq!(report.totals(), (2, Some(50.0)));
    drop(db);
    let db = Store::open(&home.0).unwrap();
    assert_eq!(db.skill_score(report.id).unwrap().totals(), (2, Some(50.0)));
    assert_eq!(db.workbook(&draft).unwrap().scores, [report.id]);
    assert!(db.history().unwrap().is_empty());
}

#[test]
fn checks_must_distinguish_alternatives_and_different_mistakes() {
    let mut test: Test = serde_json::from_value(json!({
        "setup":"Payments are 120 EUR and 80 USD. Refund 50 EUR once.",
        "task":"Show net amounts for each currency.",
        "expected":"EUR 70, USD 80",
        "alternative":"USD 80 and EUR 70",
        "checks":["+EUR 70","+USD 80","-EUR 120"],
        "counterexample":"EUR 120, USD 80",
        "second_mistake":"EUR 70, USD 30"
    }))
    .unwrap();
    assert!(test.control_issue().is_none());
    test.checks[0] = "+EUR 120".into();
    assert!(test.control_issue().unwrap().contains("Check 1"));
    test.checks[0] = "+EUR 70".into();
    test.second_mistake = "USD 80 and EUR 120".into();
    assert!(test.control_issue().is_some());
    test.alternative.clear();
    test.second_mistake.clear();
    let old = serde_json::to_value(&test).unwrap();
    assert!(old.get("alternative").is_none() && old.get("second_mistake").is_none());
    let legacy: Test = serde_json::from_value(old).unwrap();
    assert_eq!(legacy.expected, "EUR 70, USD 80");
    assert!(legacy.control_issue().is_some());
}

#[test]
fn spare_local_requests_can_recover_a_writer_failure_but_never_retry_a_refusal() {
    use std::cell::Cell;
    let (_home, db) = fixture();
    let skill = Snapshot::paste(b"Keep order".as_slice()).unwrap();
    for (code, completed, calls) in [("generation", 1, 6), ("declined", 0, 4)] {
        let sent = Cell::new(0);
        let plan = Plan::new(&skill, 1, None, Choice::Apple).unwrap();
        let d = db
            .produce(
                &skill,
                plan,
                &AtomicBool::new(false),
                |_| {},
                |_, _| Ok(()),
                |_, policy, prompt, stage, stop| {
                    sent.set(sent.get() + 1);
                    if sent.get() == 4 {
                        assert!(stage == Stage::Draft);
                        return Err(Problem::invalid(code, "No result."));
                    }
                    fake(policy, prompt, stage, stop)
                },
            )
            .unwrap();
        assert_eq!((d.completed(), sent.get()), (completed, calls));
    }
}

#[test]
fn a_failed_optional_gap_review_preserves_the_three_completed_reviews() {
    let (_home, db) = fixture();
    let skill = Snapshot::paste("Keep order".as_bytes()).unwrap();
    let d = db
        .draft_tests(
            &skill,
            10,
            None,
            &AtomicBool::new(false),
            |_| {},
            |policy, prompt, stage, stop| {
                if stage == Stage::Review && prompt.contains("Already covered") {
                    return Err(Problem::invalid("generation", "No reply."));
                }
                fake(policy, prompt, stage, stop)
            },
        )
        .unwrap();
    assert_eq!(d.reviews.len(), 3);
    assert_eq!(d.completed(), 4);
}
