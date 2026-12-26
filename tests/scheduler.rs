use mdbench::{
    policy::{Settings, ledger::Phase},
    scheduler::{Job, Limits, Next, Scheduler},
};

fn limits() -> Limits {
    Limits {
        workers: 2,
        workspaces: 5,
        execution: 4,
        judging: 2,
        providers: [("alpha".into(), 4), ("beta".into(), 2)].into(),
        aggregate: Settings::default().aggregate,
        available_budget: 10,
    }
}

fn job(position: usize) -> Job {
    Job {
        position,
        case: format!("case-{}", position / 2),
        condition: position % 2,
        phase: Phase::Execution,
        provider: "alpha".into(),
        ready_at: 0,
        resources: Settings::default().execution.resources,
        maximum: 1,
    }
}

#[test]
fn refill_both_slots_and_drain_out_of_order() {
    let mut queue = Scheduler::default();
    for i in 0..8 {
        assert!(queue.enqueue(job(i)));
    }
    assert!(!queue.enqueue(job(2)));
    let mut running = vec![];
    let mut finished = vec![];
    loop {
        match queue.next(&limits(), 0) {
            Next::Start(index) => {
                running.push(index);
                assert!(running.len() <= 2);
            }
            Next::Completion => {
                assert_eq!(running.len(), 2.min(8 - finished.len()));
                let index = running.pop().unwrap();
                assert!(queue.finish(index).is_some());
                assert!(queue.finish(index).is_none());
                finished.push(index);
            }
            Next::Done => break,
            n => panic!("unexpected {n:?}"),
        }
    }
    assert_eq!(finished.last(), Some(&0));
    finished.sort_unstable();
    assert_eq!(finished, (0..8).collect::<Vec<_>>());
}

#[test]
fn changes_in_capacity_apply_to_future_starts_and_backoff_is_shared() {
    let mut queue = Scheduler::default();
    let mut caps = limits();
    caps.workers = 5;
    caps.providers.insert("alpha".into(), 2);
    caps.execution = 1;
    for i in 0..5 {
        let mut work = job(i);
        if i == 1 || i == 2 {
            work.phase = Phase::Judging;
        }
        if i == 4 {
            work.provider = "beta".into();
        }
        queue.enqueue(work);
    }
    assert_eq!(queue.next(&caps, 0), Next::Start(0));
    assert_eq!(queue.next(&caps, 0), Next::Start(2));
    assert_eq!(queue.next(&caps, 0), Next::Completion);
    caps.workers = 1;
    queue.finish(0);
    assert_eq!(queue.next(&caps, 0), Next::Completion);
    queue.finish(2);
    queue.back_off("alpha", 100);
    queue.back_off("alpha", 10);
    assert_eq!(queue.next(&caps, 9), Next::Start(4));
    queue.finish(4);
    assert_eq!(queue.next(&caps, 10), Next::WakeAt(100));
    caps.workers = 3;
    assert!(matches!(queue.next(&caps, 100), Next::Start(_)));
    assert!(matches!(queue.next(&caps, 100), Next::Start(_)));
    assert_eq!(queue.running(), 2);
}

#[test]
fn exhaustion_returns_a_specific_limit_or_waits_for_capacity() {
    let mut queue = Scheduler::default();
    queue.enqueue(job(0));
    queue.enqueue(job(1));
    let mut caps = limits();
    caps.aggregate.memory_bytes = 1;
    assert_eq!(queue.next(&caps, 0), Next::Blocked("memory_bytes"));
    caps.aggregate.memory_bytes = job(0).resources.memory_bytes;
    assert_eq!(queue.next(&caps, 0), Next::Start(0));
    assert_eq!(queue.next(&caps, 0), Next::Completion);
    queue.finish(0);
    caps.available_budget = 0;
    assert_eq!(queue.next(&caps, 0), Next::Blocked("budget"));
    caps.available_budget = 1;
    assert_eq!(queue.next(&caps, 0), Next::Start(1));
}
