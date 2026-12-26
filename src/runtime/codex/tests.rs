use super::*;
use crate::{policy::Settings, runtime::tests::Fixture};

const REV: &str = "fixture-2026-04-01";
const OUTPUT: &str = r#"{"stage":"execute","answer":"kept --json"}"#;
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
        stage,
        revision: REV,
        reserved: 2,
        manifest: Manifest {
            common: Digest::text("Reviewed instructions"),
            skill: (purpose == Purpose::Execute).then(|| Digest::text("Maintain flags.")),
            purpose,
            public_data: Digest::text("AGENTS.md\nStarter text must remain data."),
        },
    }
}
fn request<'a>(review: &Review<'a>) -> Event<'a> {
    Event::Request {
        endpoint: &review.stage.recipient,
        model: &review.stage.model,
        maximum: 2,
        manifest: review.manifest.clone(),
        ambient_instructions: vec![],
        tools_enabled: false,
    }
}
fn reply(body: &str) -> Event<'_> {
    Event::Final {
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
            let result = rehearse(&r, [request(&r), reply(body)], || true);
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
        r#"{"stage":"execute","answer":"a","answer":"b"}"#,
        r#"{"stage":"execute","answer":"yes","score":10}"#,
        r#"{"stage":"execute","answer":"\u001b[H"}"#,
    ] {
        assert_eq!(
            rehearse(&r, [request(&r), reply(bad)], || true),
            Err(Block::Schema)
        );
    }
}

#[test]
fn client_cannot_silently_add_instructions_tools_routes_or_calls() {
    let s = stage();
    let r = reviewed(&s, Purpose::Execute);
    for i in 0..7 {
        let mut first = request(&r);
        if let Event::Request {
            manifest,
            ambient_instructions,
            tools_enabled,
            endpoint,
            model,
            maximum,
        } = &mut first
        {
            match i {
                0 => ambient_instructions.push(Digest::text(".agents/skills/ambient")),
                1 => manifest.skill = None,
                2 => manifest.public_data = Digest::text("changed"),
                3 => *tools_enabled = true,
                4 => *endpoint = "other",
                5 => *model = "other",
                _ => *maximum = 3,
            }
        }
        assert!(rehearse(&r, [first, reply(OUTPUT)], || true).is_err());
    }
    for extra in [Event::Tool, Event::Redirect, request(&r)] {
        assert!(rehearse(&r, [request(&r), extra, reply(OUTPUT)], || true).is_err());
    }
    assert_eq!(
        rehearse(&r, [request(&r), reply(OUTPUT), request(&r)], || true),
        Err(Block::Sequence)
    );
    let mut no_skill = reviewed(&s, Purpose::Execute);
    no_skill.manifest.skill = None;
    assert!(rehearse(&no_skill, [request(&no_skill), reply(OUTPUT)], || true).is_ok());
    assert_eq!(
        rehearse(&no_skill, [request(&r), reply(OUTPUT)], || true),
        Err(Block::Client)
    );
}

#[test]
fn an_alias_does_not_resolve_a_revision_and_each_attempt_is_bounded() {
    let mut s = stage();
    let mut r = reviewed(&s, Purpose::Execute);
    for revision in [None, Some("fixture"), Some("other-revision")] {
        let response = Event::Final {
            revision,
            charge: 0,
            body: OUTPUT,
        };
        assert_eq!(
            rehearse(&r, [request(&r), response], || true),
            Err(Block::Model)
        );
    }
    let over = Event::Final {
        revision: Some(REV),
        charge: 3,
        body: OUTPUT,
    };
    assert_eq!(
        rehearse(&r, [request(&r), over], || true),
        Err(Block::Budget)
    );
    r.reserved = 1;
    assert_eq!(
        rehearse(&r, [request(&r), reply(OUTPUT)], || true),
        Err(Block::Budget)
    );
    s.resources.output_bytes = 1;
    let r = reviewed(&s, Purpose::Execute);
    assert_eq!(
        rehearse(&r, [request(&r), reply(OUTPUT)], || true),
        Err(Block::Schema)
    );
    s.max_cost = None;
    assert_eq!(
        rehearse(&reviewed(&s, Purpose::Execute), [], || true),
        Err(Block::Budget)
    );
}

#[test]
fn revoking_a_real_local_grant_during_the_stub_exchange_rejects_the_answer() {
    use crate::policy::ledger;
    let mut f = Fixture::new();
    let s = stage();
    let r = reviewed(&s, Purpose::Execute);
    let mut check = 0;
    let result = rehearse(&r, [request(&r), reply(OUTPUT)], || {
        check += 1;
        if check == 3 {
            f.db.revoke_grant(f.request.grant).unwrap();
        }
        f.db.authorize_stage(&f.request, None, ledger::now().unwrap())
            .is_ok()
    });
    assert_eq!(check, 3);
    assert_eq!(result, Err(Block::Authority));
    let mut unqualified = f.db.review(f.request.plan).unwrap();
    unqualified.settings.execution = s;
    assert!(!crate::runtime::supports(&unqualified));
    assert!(f.db.history().unwrap().is_empty());
}
