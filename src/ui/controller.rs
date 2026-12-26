use super::{
    History, Overlay, Screen, draft,
    events::{Selection, Update},
    frame::Confirm,
    plan,
    reader::{Card, Reader},
    recover::Choice,
};
use mdbench::{
    cli,
    report::{Problem, Result},
    run::Receipt,
};
use std::sync::atomic::Ordering;

impl Screen {
    pub fn error(&mut self, e: Problem) {
        self.overlay = Some(Overlay::new("mdBench", e.message));
    }

    pub fn review_action(&mut self, action: Result<draft::Action>) {
        match action {
            Ok(draft::Action::Back) => {
                let saved = self.review.take().and_then(|r| r.saved_id());
                if let Some(id) = saved {
                    self.defer(move || {
                        let mut history = History::load();
                        history.select_draft(id);
                        Ok(Box::new(move |s| s.history = history))
                    })
                }
            }
            Ok(draft::Action::Launch(work)) => self.launch(work),
            Ok(draft::Action::Stay) => {}
            Err(e) => self.error(e),
        }
    }

    pub fn present(&mut self, mut next: Reader) {
        if let (Some(reader), Card::Run(view, _)) = (&mut self.reader, &next.card)
            && let Card::Run(old, _) = &reader.card
            && old.run.id == view.run.id
            && old.grade_set == view.grade_set
        {
            reader.update_from(next);
            reader.running = self.active.is_some();
            if let Some(focus) = reader.selection() {
                self.feed.request(focus);
            }
            return;
        }
        if let Some(review) = self.review.take() {
            next.row = review.row;
        }
        next.running = self.active.is_some();
        self.reader = Some(next);
        self.choosing = false;
        self.version = None;
    }

    pub fn launch(&mut self, work: plan::Approved) {
        match plan::Active::start(work) {
            Ok(active) => {
                self.feed = Default::default();
                if active.resume.is_none() {
                    self.reader = None;
                } else if let Some(reader) = &mut self.reader {
                    reader.stopping = false;
                    reader.running = true
                }
                self.active = Some(active);
            }
            Err(e) => self.error(e),
        }
    }

    pub fn interrupt(&mut self) {
        if let Some(a) = &self.active {
            a.stop.store(true, Ordering::Release);
        }
        if let Some(r) = &mut self.reader {
            r.stopping = true;
        }
        self.confirm = None;
    }

    pub fn ask_stop(&mut self) {
        if self.active.as_ref().is_some_and(|a| a.author.is_some()) {
            self.confirm = Some((
                Choice::Stop,
                Confirm::new(
                    "Stop draft work?",
                    "Keep completed tests and checks. Continue later from Main.".into(),
                    "Stop and save",
                ),
            ));
            return;
        }
        self.confirm = Some((
            Choice::Stop,
            Confirm::new(
                "Stop and keep results?",
                "Cancel keeps running. Stopping saves completed trials and releases unsent work."
                    .into(),
                "Stop and save",
            ),
        ));
    }

    fn completed(&mut self, result: Result<Receipt>) {
        let active = self.active.take();
        let author = active.as_ref().and_then(|a| a.author);
        let resume = active.and_then(|a| a.resume);
        self.feed = Default::default();
        if let Some(r) = &mut self.reader {
            r.running = false
        }
        self.confirm = None;
        if let Some(id) = author {
            self.defer(move || {
                let history = History::load();
                let next = cli::history().and_then(|db| draft::Review::authored(&db, id));
                Ok(Box::new(move |s| {
                    s.history = history;
                    s.history.select_draft(id);
                    s.choosing = false;
                    if let Ok(next) = next {
                        s.present_draft(next);
                    } else if result.is_ok() {
                        s.error(Problem::failed("Reopen the saved draft from Main."))
                    }
                    if let Err(e) = result {
                        s.error(e)
                    }
                }))
            });
            return;
        }
        let shown = self.reader.as_ref().and_then(Reader::selection);
        self.defer(move || {
            let history = History::load();
            let card = result.and_then(|receipt| {
                let id = match shown {
                    Some(Selection::Run(id, _, _)) if receipt.runs.contains(&id) => Some(id),
                    _ => resume.or_else(|| receipt.runs.first().copied()),
                }
                .ok_or_else(|| Problem::failed("Check the saved request in history."))?;
                let focus = match shown {
                    Some(Selection::Run(other, _, focus)) if other == id => focus,
                    _ => None,
                };
                Reader::from_receipt(&cli::history()?, &receipt, id, focus)
            });
            Ok(Box::new(move |s| {
                s.history = history;
                match card {
                    Ok(card) => s.present(card),
                    Err(e) => s.error(e),
                }
            }))
        });
    }

    fn present_draft(&mut self, next: draft::Review) {
        if let Some(old) = self.review.as_mut() {
            old.refresh(next)
        } else {
            self.review = Some(next)
        }
    }
    pub fn poll(&mut self) -> bool {
        if self.job.is_some() {
            let done = self.drain_job();
            if done && matches!(self.discovery, Some(super::discovery::Panel::Busy(..))) {
                self.discovery = None;
            }
            return done || self.discovery.is_some();
        }
        if let Some(result) = self.active.as_mut().and_then(plan::Active::finished) {
            self.completed(result);
            return false;
        }
        if let Some(active) = &self.active {
            let read = self
                .reader
                .as_ref()
                .and_then(Reader::selection)
                .or_else(|| active.author.map(Selection::Draft))
                .unwrap_or_else(|| Selection::Launch(active.key.clone()));
            self.feed.request(read);
        }
        match self.feed.poll() {
            Some(Ok(Update::Draft(next))) => self.present_draft(*next),
            Some(Ok(Update::Open(card))) => self.present(*card),
            Some(Ok(Update::Refresh(view, group))) => {
                if let Some(r) = &mut self.reader {
                    r.progress(view, group);
                }
            }
            Some(Err(e)) if self.active.is_none() => self.error(e),
            _ => return false,
        }
        true
    }
}
