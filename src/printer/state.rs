//! Which printers are known, which one is selected and what each one is doing.

use super::{Details, Found, Link, PrinterId, Problem};
use crate::i18n::fl;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum State {
    /// Connected, and not asked for its status.
    Available,
    /// Waiting for the reply to the query with this ticket.
    Querying(u64),
    Ready(Details),
    /// Sending the job with this ticket. The status read before it is kept.
    Printing(u64, Details, Progress),
    Failed(Problem),
    Disconnected,
}

/// How far a job is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Progress {
    pub(crate) copy: u8,
    pub(crate) copies: u8,
}

impl State {
    /// What the printer last reported, while it is usable.
    pub(crate) fn details(&self) -> Option<&Details> {
        match self {
            Self::Ready(details) | Self::Printing(_, details, _) => Some(details),
            _ => None,
        }
    }

    pub(crate) fn summary(&self) -> String {
        match self {
            Self::Available => fl!("available"),
            Self::Querying(_) => fl!("reading-status"),
            Self::Ready(_) => fl!("ready"),
            Self::Printing(_, _, progress) if progress.copies > 1 => fl!(
                "printing-copy-of-copies",
                copy = progress.copy.to_string(),
                copies = progress.copies.to_string()
            ),
            Self::Printing(..) => fl!("printing"),
            Self::Failed(problem) => problem.summary(),
            Self::Disconnected => fl!("disconnected"),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Printer {
    pub(crate) id: PrinterId,
    pub(crate) model: String,
    pub(crate) serial: Option<String>,
    pub(crate) link: Link,
    pub(crate) state: State,
    /// Set for a printer that must not be opened.
    pub(crate) blocked: bool,
}

/// A status request to run; its reply goes to [`Printers::reply`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Query {
    pub(crate) id: PrinterId,
    pub(crate) link: Link,
    ticket: u64,
}

#[derive(Debug, Clone, Default)]
pub(crate) struct Printers {
    list: Vec<Printer>,
    selected: Option<PrinterId>,
    /// Why the last scan failed.
    pub(crate) scan_problem: Option<Problem>,
    /// Numbers the queries, so that the reply to an outdated one is ignored.
    tickets: u64,
}

impl Printers {
    pub(crate) fn list(&self) -> &[Printer] {
        &self.list
    }

    pub(crate) fn selected(&self) -> Option<&Printer> {
        let id = self.selected.as_ref()?;
        self.list.iter().find(|printer| &printer.id == id)
    }

    /// Take the result of a scan into account.
    pub(crate) fn scanned(&mut self, scan: Result<Vec<Found>, Problem>) -> Option<Query> {
        let found = match scan {
            Ok(found) => found,
            Err(problem) => {
                // The known printers stay: a failed scan says nothing about them.
                self.scan_problem = Some(problem);
                return None;
            }
        };
        self.scan_problem = None;

        let selected = self.selected.clone();
        let previous = std::mem::take(&mut self.list);
        let mut reconnected = false;
        for found in found {
            let old = previous.iter().find(|printer| printer.id == found.id);
            // A new address means that the printer was reconnected, even if no
            // scan happened while it was away.
            let unchanged = old.filter(|old| {
                old.link == found.link
                    && old.state != State::Disconnected
                    && old.blocked == found.blocked.is_some()
            });
            let state = match (unchanged, &found.blocked) {
                (Some(old), _) => old.state.clone(),
                (None, Some(problem)) => State::Failed(problem.clone()),
                (None, None) => State::Available,
            };
            reconnected |= unchanged.is_none() && selected.as_ref() == Some(&found.id);
            self.list.push(Printer {
                blocked: found.blocked.is_some(),
                id: found.id,
                model: found.model,
                serial: found.serial,
                link: found.link,
                state,
            });
        }

        // The selected printer stays listed while it is away, so the user sees
        // what happened to it.
        if let Some(mut lost) = previous
            .into_iter()
            .find(|printer| Some(&printer.id) == selected.as_ref())
            && !self.list.iter().any(|printer| printer.id == lost.id)
        {
            lost.state = State::Disconnected;
            self.list.push(lost);
        }

        if self.selected.is_none() {
            let id = self.only_candidate()?;
            return self.select(&id);
        }
        if reconnected { self.refresh() } else { None }
    }

    /// The printer to select without asking: the only usable one, or else the
    /// only one, so that its problem is shown.
    fn only_candidate(&self) -> Option<PrinterId> {
        let mut usable = self.list.iter().filter(|printer| !printer.blocked);
        match (usable.next(), usable.next(), self.list.as_slice()) {
            (Some(printer), None, _) | (None, None, [printer]) => Some(printer.id.clone()),
            _ => None,
        }
    }

    pub(crate) fn select(&mut self, id: &PrinterId) -> Option<Query> {
        if !self.list.iter().any(|printer| &printer.id == id) {
            return None;
        }
        self.selected = Some(id.clone());
        self.refresh()
    }

    /// Ask the selected printer for its status, unless that is impossible or
    /// already under way.
    pub(crate) fn refresh(&mut self) -> Option<Query> {
        let id = self.selected.as_ref()?;
        let printer = self.list.iter_mut().find(|printer| &printer.id == id)?;
        // Two queries at once would report the printer as used by another, and
        // so would a query during a job.
        let busy = matches!(
            printer.state,
            State::Querying(_) | State::Printing(..) | State::Disconnected
        );
        if printer.blocked || busy {
            return None;
        }
        self.tickets += 1;
        printer.state = State::Querying(self.tickets);
        Some(Query {
            id: printer.id.clone(),
            link: printer.link.clone(),
            ticket: self.tickets,
        })
    }

    /// Reserve the selected printer for a job, if it is ready. The result of
    /// the job goes to [`Printers::printed`].
    pub(crate) fn print(&mut self, copies: u8) -> Option<Query> {
        let id = self.selected.as_ref()?;
        let printer = self.list.iter_mut().find(|printer| &printer.id == id)?;
        let State::Ready(details) = &printer.state else {
            return None;
        };
        self.tickets += 1;
        let progress = Progress { copy: 1, copies };
        printer.state = State::Printing(self.tickets, details.clone(), progress);
        Some(Query {
            id: printer.id.clone(),
            link: printer.link.clone(),
            ticket: self.tickets,
        })
    }

    /// A copy of the job is being sent.
    pub(crate) fn sending(&mut self, job: &Query, copy: u8) {
        for printer in self.list.iter_mut().filter(|printer| printer.id == job.id) {
            if let State::Printing(ticket, _, progress) = &mut printer.state
                && *ticket == job.ticket
            {
                progress.copy = copy;
            }
        }
    }

    pub(crate) fn printed(&mut self, job: &Query, result: &Result<(), Problem>) {
        let waiting = self.list.iter_mut().find(|printer| {
            printer.id == job.id
                && matches!(printer.state, State::Printing(ticket, ..) if ticket == job.ticket)
        });
        let Some(printer) = waiting else { return };
        let State::Printing(_, details, _) = &printer.state else {
            return;
        };
        printer.state = match result {
            Ok(()) => State::Ready(details.clone()),
            Err(Problem::Disconnected) => State::Disconnected,
            // The tape is not the one last read: it has to be read again.
            Err(Problem::NoTape | Problem::WrongTape { .. } | Problem::TapeSettings) => {
                State::Available
            }
            Err(problem) => State::Failed(problem.clone()),
        };
    }

    pub(crate) fn reply(&mut self, query: &Query, reply: Result<Details, Problem>) {
        let waiting = self.list.iter_mut().find(|printer| {
            printer.id == query.id && printer.state == State::Querying(query.ticket)
        });
        if let Some(printer) = waiting {
            printer.state = match reply {
                Ok(details) => State::Ready(details),
                Err(Problem::Disconnected) => State::Disconnected,
                Err(problem) => State::Failed(problem),
            };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn found(id: &str, address: u8) -> Found {
        Found {
            id: PrinterId(id.into()),
            model: "PT-E560BT".into(),
            serial: None,
            link: Link::Usb { bus: 1, address },
            blocked: None,
        }
    }

    fn blocked(id: &str) -> Found {
        Found {
            blocked: Some(Problem::EditorLite),
            ..found(id, 9)
        }
    }

    fn selected(printers: &Printers) -> (&str, &State) {
        let printer = printers.selected().expect("a printer is selected");
        (&printer.id.0, &printer.state)
    }

    #[test]
    fn a_single_usable_printer_is_selected_and_queried() {
        let mut printers = Printers::default();

        let query = printers.scanned(Ok(vec![blocked("lite"), found("a", 2)]));

        assert_eq!(query.expect("a query").id.0, "a");
        assert!(matches!(selected(&printers).1, State::Querying(_)));
    }

    #[test]
    fn the_user_chooses_between_several_usable_printers() {
        let mut printers = Printers::default();

        assert_eq!(
            printers.scanned(Ok(vec![found("a", 2), found("b", 3)])),
            None
        );
        assert!(printers.selected().is_none());

        let query = printers.select(&PrinterId("b".into()));
        assert_eq!(query.expect("a query").id.0, "b");
    }

    #[test]
    fn a_lone_unusable_printer_is_selected_but_never_queried() {
        let mut printers = Printers::default();

        assert_eq!(printers.scanned(Ok(vec![blocked("lite")])), None);
        assert_eq!(
            selected(&printers),
            ("lite", &State::Failed(Problem::EditorLite))
        );
        assert_eq!(printers.refresh(), None);
    }

    #[test]
    fn an_unplugged_selection_stays_listed_and_is_queried_when_it_returns() {
        let mut printers = Printers::default();
        let query = printers.scanned(Ok(vec![found("a", 2)])).expect("a query");
        printers.reply(&query, Ok(Details::default()));

        assert_eq!(printers.scanned(Ok(Vec::new())), None);
        assert_eq!(selected(&printers), ("a", &State::Disconnected));

        let query = printers.scanned(Ok(vec![found("a", 3)]));
        assert_eq!(
            query.expect("a query").link,
            Link::Usb { bus: 1, address: 3 }
        );
    }

    fn ready() -> Printers {
        let mut printers = Printers::default();
        let query = printers.scanned(Ok(vec![found("a", 2)])).expect("a query");
        printers.reply(&query, Ok(Details::default()));
        printers
    }

    #[test]
    fn a_printer_is_left_alone_while_it_prints() {
        let mut printers = ready();

        let job = printers.print(1).expect("a job");

        assert!(matches!(selected(&printers).1, State::Printing(..)));
        assert_eq!(printers.refresh(), None);
        assert_eq!(printers.print(1), None);
        assert_eq!(printers.scanned(Ok(vec![found("a", 2)])), None);
        printers.printed(&job, &Ok(()));
        assert_eq!(selected(&printers).1, &State::Ready(Details::default()));
    }

    #[test]
    fn a_job_of_several_copies_says_which_one_is_printing() {
        let mut printers = ready();
        let job = printers.print(5).expect("a job");

        printers.sending(&job, 2);

        assert_eq!(selected(&printers).1.summary(), "Printing 2 of 5…");
    }

    #[test]
    fn a_failed_job_leaves_its_problem_on_the_printer() {
        let mut printers = ready();
        let job = printers.print(1).expect("a job");

        printers.printed(&job, &Err(Problem::Unconfirmed));

        assert_eq!(selected(&printers).1, &State::Failed(Problem::Unconfirmed));
    }

    #[test]
    fn a_refused_tape_is_read_again() {
        let mut printers = ready();
        let job = printers.print(1).expect("a job");

        printers.printed(&job, &Err(Problem::NoTape));

        assert!(printers.refresh().is_some());
    }

    #[test]
    fn a_printer_unplugged_during_a_job_stays_disconnected() {
        let mut printers = ready();
        let job = printers.print(1).expect("a job");

        printers.scanned(Ok(Vec::new()));
        printers.printed(&job, &Ok(()));

        assert_eq!(selected(&printers).1, &State::Disconnected);
    }

    #[test]
    fn an_unrelated_change_does_not_query_the_printer_again() {
        let mut printers = Printers::default();
        let query = printers.scanned(Ok(vec![found("a", 2)])).expect("a query");
        printers.reply(&query, Ok(Details::default()));

        assert_eq!(
            printers.scanned(Ok(vec![found("a", 2), found("b", 3)])),
            None
        );
        assert_eq!(selected(&printers).1, &State::Ready(Details::default()));
    }

    #[test]
    fn a_reply_that_arrives_after_an_unplug_is_ignored() {
        let mut printers = Printers::default();
        let outdated = printers.scanned(Ok(vec![found("a", 2)])).expect("a query");
        printers.scanned(Ok(Vec::new()));

        printers.reply(&outdated, Ok(Details::default()));

        assert_eq!(selected(&printers).1, &State::Disconnected);
    }

    #[test]
    fn a_printer_is_never_queried_twice_at_once() {
        let mut printers = Printers::default();
        printers.scanned(Ok(vec![found("a", 2)]));

        assert_eq!(printers.refresh(), None);
    }

    #[test]
    fn a_failed_scan_keeps_the_known_printers() {
        let mut printers = Printers::default();
        printers.scanned(Ok(vec![found("a", 2)]));

        printers.scanned(Err(Problem::NoReply));

        assert_eq!(printers.list().len(), 1);
        assert_eq!(printers.scan_problem, Some(Problem::NoReply));
    }
}
