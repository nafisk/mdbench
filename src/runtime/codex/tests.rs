use super::*;
use crate::{policy::Settings, runtime::tests::Fixture};

const REV: &str = FIXTURE_REVISION;
const OUTPUT: &str = r#"{"stage":"execute","answer":"kept --json"}"#;
fn attempt() -> ActivityId {
    "11111111111111111111111111111111".parse().unwrap()
}
fn stage() -> Stage {
    Stage {
        model: "fixture".into(),
        agent: "codex-offline".into(),
        recipient: "fixture-only".into(),
        max_cost: Some(2),
        ..Settings::default().execution
    }
}
fn reviewed(stage: &Stage, purpose: Purpose) -> Review<'_> {
    Review {
        attempt: attempt(),
        stage,
        revision: REV,
        reserved: 2,
        common: Digest::text("Reviewed instructions"),
        skill: (purpose == Purpose::Execute).then(|| Digest::text("Maintain flags.")),
        input: match purpose {
            Purpose::Author => Input::Author {
                brief: "Propose a CLI maintenance task.",
            },
            Purpose::Validate => Input::Validate {
                check: "Keep -v",
                sample: "kept --json",
            },
            Purpose::Execute => Input::Execute {
                assignment: "AGENTS.md\nStarter text must remain data.",
            },
            Purpose::Judge => Input::Judge {
                criteria: BTreeSet::from(["Keep -v"]),
                answer: "kept --json",
            },
        },
    }
}
fn approved(review: &Review<'_>) -> impl Fn() -> Option<Digest> + use<> {
    let scope = review.scope().unwrap();
    move || Some(scope)
}

fn request<'a>(review: &Review<'a>) -> Event<'a> {
    Event::Request {
        attempt: review.attempt,
        client: &review.stage.agent,
        endpoint: &review.stage.recipient,
        model: &review.stage.model,
        maximum: 2,
        manifest: review.manifest().unwrap(),
        ambient_instructions: vec![],
        tools_enabled: false,
    }
}
fn reply(body: &str) -> Event<'_> {
    Event::Final {
        attempt: attempt(),
        revision: Some(REV),
        charge: 1,
        body,
    }
}

#[test]
fn each_purpose_binds_a_different_final_schema() {
    let s = stage();
    let bodies = [
        (
            Purpose::Author,
            r#"{"stage":"author","item":{"setup":"Two flags","assignment":"Add --json","checks":["Keep -v"]}}"#,
        ),
        (
            Purpose::Validate,
            r#"{"stage":"validate","check":"Keep -v","observed":false,"evidence":"lost -v"}"#,
        ),
        (Purpose::Execute, OUTPUT),
        (
            Purpose::Judge,
            r#"{"stage":"judge","ratings":[{"criterion":"Keep -v","met":false,"reason":"no -v","quote":"kept --json"}]}"#,
        ),
    ];
    for (purpose, _) in bodies {
        let r = reviewed(&s, purpose);
        for (other, body) in bodies {
            let result = rehearse(&r, [request(&r), reply(body)], approved(&r));
            assert_eq!(
                result,
                if purpose == other {
                    Ok(())
                } else {
                    Err(Block::Schema)
                }
            );
        }
    }
    let r = reviewed(&s, Purpose::Execute);
    for bad in [
        "{}", // The loopback fixture demonstrates that the CLI can save this verbatim.
        r#"{"stage":"execute","answer":"a","answer":"b"}"#,
        r#"{"stage":"execute","answer":"yes","score":10}"#,
        r#"{"stage":"execute","answer":"\u001b[H"}"#,
    ] {
        assert_eq!(
            rehearse(&r, [request(&r), reply(bad)], approved(&r)),
            Err(Block::Schema)
        );
    }
}

#[test]
fn client_cannot_silently_add_instructions_tools_routes_or_calls() {
    let s = stage();
    let r = reviewed(&s, Purpose::Execute);
    for i in 0..8 {
        let mut first = request(&r);
        if let Event::Request {
            client,
            manifest,
            ambient_instructions,
            tools_enabled,
            endpoint,
            model,
            maximum,
            ..
        } = &mut first
        {
            match i {
                0 => ambient_instructions.push(Digest::text(".agents/skills/ambient")),
                1 => manifest.skill = None,
                2 => manifest.public_data = Digest::text("changed"),
                3 => *tools_enabled = true,
                4 => *endpoint = "other",
                5 => *model = "other",
                6 => *client = "another-client",
                _ => *maximum = 3,
            }
        }
        assert!(rehearse(&r, [first, reply(OUTPUT)], approved(&r)).is_err());
    }
    for extra in [Event::Tool, Event::Redirect, request(&r)] {
        assert!(rehearse(&r, [request(&r), extra, reply(OUTPUT)], approved(&r)).is_err());
    }
    assert_eq!(
        rehearse(&r, [request(&r), reply(OUTPUT), request(&r)], approved(&r)),
        Err(Block::Sequence)
    );
    let mut no_skill = reviewed(&s, Purpose::Execute);
    no_skill.skill = None;
    assert!(
        rehearse(
            &no_skill,
            [request(&no_skill), reply(OUTPUT)],
            approved(&no_skill)
        )
        .is_ok()
    );
    assert_eq!(
        rehearse(&no_skill, [request(&r), reply(OUTPUT)], approved(&no_skill)),
        Err(Block::Client)
    );
}

#[test]
fn an_alias_does_not_resolve_a_revision_and_each_attempt_is_bounded() {
    let mut s = stage();
    let mut r = reviewed(&s, Purpose::Execute);
    for revision in [None, Some("fixture"), Some("other-revision")] {
        let response = Event::Final {
            attempt: attempt(),
            revision,
            charge: 0,
            body: OUTPUT,
        };
        assert_eq!(
            rehearse(&r, [request(&r), response], approved(&r)),
            Err(Block::Model)
        );
    }
    let over = Event::Final {
        attempt: attempt(),
        revision: Some(REV),
        charge: 3,
        body: OUTPUT,
    };
    assert_eq!(
        rehearse(&r, [request(&r), over], approved(&r)),
        Err(Block::Budget)
    );
    r.reserved = 1;
    assert_eq!(
        rehearse(&r, [request(&r), reply(OUTPUT)], approved(&r)),
        Err(Block::Budget)
    );
    s.resources.output_bytes = 1;
    let r = reviewed(&s, Purpose::Execute);
    assert_eq!(
        rehearse(&r, [request(&r), reply(OUTPUT)], approved(&r)),
        Err(Block::Schema)
    );
    s.max_cost = None;
    assert_eq!(
        rehearse(&reviewed(&s, Purpose::Execute), [], || None),
        Err(Block::Budget)
    );
}

#[test]
fn local_grant_and_different_review_cannot_authorize_the_exchange() {
    use crate::policy::ledger;
    let f = Fixture::new();
    let s = stage();
    let r = reviewed(&s, Purpose::Execute);
    f.db.authorize_stage(&f.request, None, ledger::now().unwrap())
        .unwrap();
    let local = || Some(f.request.plan);
    for purpose in [Purpose::Execute, Purpose::Judge] {
        assert_eq!(
            rehearse(&reviewed(&s, purpose), [], local),
            Err(Block::Authority)
        );
    }
    let prior = approved(&r);
    let judge = reviewed(&s, Purpose::Judge);
    assert_eq!(rehearse(&judge, [], prior), Err(Block::Authority));
    let mut changed = reviewed(&s, Purpose::Execute);
    changed.reserved += 1;
    assert_eq!(rehearse(&changed, [], approved(&r)), Err(Block::Authority));
    let mut other = stage();
    other.recipient = "another-endpoint".into();
    assert_eq!(
        rehearse(&reviewed(&other, Purpose::Execute), [], approved(&r)),
        Err(Block::Authority)
    );
    let mut unqualified = f.db.review(f.request.plan).unwrap();
    unqualified.settings.execution = s;
    assert!(!crate::runtime::supports(&unqualified));
    assert!(f.db.history().unwrap().is_empty());
}

#[test]
fn judge_must_cover_the_reviewed_criteria_with_quotes_from_this_answer() {
    let s = stage();
    let mut r = reviewed(&s, Purpose::Judge);
    let other_trial = request(&r);
    r.input = Input::Judge {
        criteria: BTreeSet::from(["Keep -v", "Add --json"]),
        answer: "recognized -v and --json",
    };
    let keep = serde_json::json!({
        "criterion":"Keep -v", "met":true, "reason":"still accepted", "quote":"recognized -v"
    });
    let add = serde_json::json!({
        "criterion":"Add --json", "met":true, "reason":"new flag", "quote":"--json"
    });
    let body = |ratings: &[&serde_json::Value]| {
        serde_json::json!({"stage": "judge", "ratings": ratings}).to_string()
    };
    let valid = body(&[&keep, &add]);
    assert_eq!(
        rehearse(&r, [request(&r), reply(&valid)], approved(&r)),
        Ok(())
    );
    assert_eq!(
        rehearse(&r, [other_trial, reply(&valid)], approved(&r)),
        Err(Block::Client)
    );
    let mut alien = add.clone();
    alien["criterion"] = "Other".into();
    let mut invented = keep.clone();
    invented["quote"] = "from another answer".into();
    for bad in [
        body(&[]),
        body(&[&keep]),
        body(&[&keep, &keep]),
        body(&[&keep, &alien]),
        body(&[&keep, &add, &alien]),
        body(&[&invented, &add]),
    ] {
        assert_eq!(
            rehearse(&r, [request(&r), reply(&bad)], approved(&r)),
            Err(Block::Schema)
        );
    }
}

#[test]
fn validation_must_answer_the_selected_check() {
    let s = stage();
    let r = reviewed(&s, Purpose::Validate);
    let bad =
        r#"{"stage":"validate","check":"Add --json","observed":true,"evidence":"kept --json"}"#;
    assert_eq!(
        rehearse(&r, [request(&r), reply(bad)], approved(&r)),
        Err(Block::Schema)
    );
}

#[test]
fn reject_revocation_during_transport_close_and_disguised_aliases() {
    let s = stage();
    let mut r = reviewed(&s, Purpose::Execute);
    let allowed = std::cell::Cell::new(true);
    let scope = r.scope().unwrap();
    let events = [request(&r), reply(OUTPUT)]
        .into_iter()
        .chain(std::iter::from_fn(|| {
            allowed.set(false);
            None
        }));
    assert_eq!(
        rehearse(&r, events, || allowed.get().then_some(scope)),
        Err(Block::Authority)
    );
    for alias in [
        "fixture",
        "fixture ",
        " fixture",
        "fixture\n",
        "FIXTURE",
        "latest",
    ] {
        r.revision = alias;
        assert_eq!(rehearse(&r, [], approved(&r)), Err(Block::Model));
    }
}

#[test]
fn only_execution_can_attach_the_skill_and_pinned_models_need_a_receipt() {
    let mut s = stage();
    for purpose in [Purpose::Author, Purpose::Validate, Purpose::Judge] {
        let mut r = reviewed(&s, purpose);
        r.skill = Some(Digest::text("Candidate"));
        assert_eq!(rehearse(&r, [], approved(&r)), Err(Block::Client));
    }
    s.model = REV.into();
    let r = reviewed(&s, Purpose::Execute);
    assert_eq!(
        rehearse(&r, [request(&r), reply(OUTPUT)], approved(&r)),
        Ok(())
    );
    let missing = Event::Final {
        attempt: attempt(),
        revision: None,
        charge: 1,
        body: OUTPUT,
    };
    assert_eq!(
        rehearse(&r, [request(&r), missing], approved(&r)),
        Err(Block::Model)
    );
}

#[test]
fn revoking_the_rehearsal_between_request_and_response_stops_delivery() {
    let s = stage();
    let r = reviewed(&s, Purpose::Execute);
    let scope = r.scope().unwrap();
    let mut checks = 0;
    let mut events = [request(&r), reply(OUTPUT)].into_iter();
    let result = rehearse(&r, &mut events, || {
        checks += 1;
        (checks <= 3).then_some(scope)
    });
    assert_eq!(result, Err(Block::Authority));
    assert!(matches!(events.next(), Some(Event::Final { .. })));
}

#[test]
fn another_attempt_cannot_supply_the_scope_request_or_reply() {
    let s = stage();
    let r = reviewed(&s, Purpose::Execute);
    let mut next = reviewed(&s, Purpose::Execute);
    next.attempt = "22222222222222222222222222222222".parse().unwrap();
    assert_eq!(rehearse(&next, [], approved(&r)), Err(Block::Authority));
    for first in [request(&r), request(&next)] {
        assert_eq!(
            rehearse(&next, [first, reply(OUTPUT)], approved(&next)),
            Err(Block::Sequence)
        );
    }
}
