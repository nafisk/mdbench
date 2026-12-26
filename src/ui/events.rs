//! A bounded stream of committed snapshots. The UI never waits for SQLite.
use super::{
    Screen,
    reader::{Reader, context},
};
use mdbench::{
    cli,
    identity::{ActivityId, Digest},
    report::{Problem, Result},
    run::RunView,
    store::Store,
};
use std::{
    sync::mpsc::{self, Receiver, SyncSender, TryRecvError},
    thread,
};

pub(super) type Apply = Box<dyn FnOnce(&mut Screen) + Send>;
pub(super) type Job = thread::JoinHandle<Result<Apply>>;

impl Screen {
    // Rare operations (opening a draft, granting or planning) have one owner.
    // Only its returned value crosses back into the widget callbacks.
    pub fn defer(&mut self, work: impl FnOnce() -> Result<Apply> + Send + 'static) {
        debug_assert!(self.job.is_none());
        match thread::Builder::new()
            .name("mdbench-plan".into())
            .spawn(work)
        {
            Ok(task) => self.job = Some(task),
            Err(_) => self.error(Problem::failed("Could not start the local planner.")),
        }
    }
    pub fn drain_job(&mut self) -> bool {
        if !self.job.as_ref().is_some_and(Job::is_finished) {
            return false;
        }
        let result = self
            .job
            .take()
            .unwrap()
            .join()
            .unwrap_or_else(|_| Err(Problem::failed("Local task stopped. Check history.")));
        match result {
            Ok(apply) => apply(self),
            Err(e) => self.error(e),
        }
        true
    }
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub(super) enum Selection {
    Launch(String),
    Draft(ActivityId),
    Run(ActivityId, Option<Digest>, Option<(usize, usize)>),
}
pub(super) enum Update {
    Draft(Box<super::draft::Review>),
    Open(Box<Reader>),
    Refresh(Box<RunView>, Vec<context::Member>),
}
impl Selection {
    fn read(&self, db: &Store) -> Result<Update> {
        Ok(match self {
            Self::Draft(id) => Update::Draft(Box::new(super::draft::Review::authored(db, *id)?)),
            Self::Launch(key) => {
                let request = db.lookup(key)?;
                let id = request
                    .runs
                    .first()
                    .ok_or_else(|| Problem::failed("Waiting for saved trials."))?;
                Update::Open(Box::new(Reader::from_receipt(db, &request, *id, None)?))
            }
            Self::Run(id, set, focus) => {
                let view = db.inspect_set(*id, *focus, *set)?;
                let group = if view.status == "active" {
                    context::members(db, &view)
                } else {
                    vec![]
                };
                Update::Refresh(Box::new(view), group)
            }
        })
    }
}

// A snapshot replaces every changed row together. At most one read is in
// flight and one focus is pending. Intermediate ticks need no queue entries.
#[derive(Default)]
pub(super) struct Feed {
    channel: Option<Channel>,
    wanted: Option<Selection>,
    pending: bool,
    busy: bool,
}
struct Channel {
    ask: SyncSender<Selection>,
    ready: Receiver<(Selection, Result<Update>)>,
}

fn channel() -> Result<Channel> {
    let (ask, rx) = mpsc::sync_channel::<Selection>(1);
    let (tx, ready) = mpsc::sync_channel(1);
    thread::Builder::new()
        .name("mdbench-reader".into())
        .spawn(move || {
            let mut db = None;
            while let Ok(request) = rx.recv() {
                let update = (|| {
                    if db.is_none() {
                        db = Some(cli::history()?);
                    }
                    request.read(db.as_ref().unwrap())
                })();
                if tx.send((request, update)).is_err() {
                    break;
                }
            }
        })
        .map_err(|_| Problem::failed("Could not start the local reader."))?;
    Ok(Channel { ask, ready })
}
impl Feed {
    pub fn request(&mut self, focus: Selection) {
        self.wanted = Some(focus);
        self.pending = true;
    }
    pub fn poll(&mut self) -> Option<Result<Update>> {
        if self.pending && !self.busy {
            if self.channel.is_none() {
                match channel() {
                    Ok(c) => self.channel = Some(c),
                    Err(e) => {
                        self.pending = false;
                        return Some(Err(e));
                    }
                }
            }
            let c = self.channel.as_ref()?;
            self.pending = false;
            if c.ask.try_send(self.wanted.clone()?).is_err() {
                *self = Self::default();
                return Some(Err(Problem::failed("Snapshot reader stopped.")));
            }
            self.busy = true;
        }
        if !self.busy {
            return None;
        }
        match self.channel.as_ref()?.ready.try_recv() {
            Ok((focus, update)) => {
                self.busy = false;
                if Some(&focus) == self.wanted.as_ref() {
                    Some(update)
                } else {
                    self.pending = true;
                    None
                }
            }
            Err(TryRecvError::Empty) => None,
            Err(TryRecvError::Disconnected) => {
                *self = Self::default();
                Some(Err(Problem::failed("Snapshot reader stopped.")))
            }
        }
    }
}

#[test]
fn busy_reader_keeps_only_latest_focus_and_reloads_after_a_gap() {
    let (ask, rx) = mpsc::sync_channel(1);
    let (tx, ready) = mpsc::sync_channel(1);
    let mut feed = Feed {
        channel: Some(Channel { ask, ready }),
        ..Feed::default()
    };
    let run = ActivityId::new().unwrap();
    let focus = |n| Selection::Run(run, None, Some((n, 1)));
    feed.request(focus(1));
    assert!(feed.poll().is_none());
    let stale = rx.try_recv().unwrap();
    for i in 2..=50_000 {
        feed.request(focus(i));
        assert!(feed.poll().is_none());
    }
    assert!(rx.try_recv().is_err());
    tx.send((stale, Err(Problem::failed("stale error"))))
        .unwrap();
    assert!(feed.poll().is_none());
    assert!(feed.poll().is_none());
    assert_eq!(rx.try_recv().unwrap(), focus(50_000));
    assert!(rx.try_recv().is_err());
}
