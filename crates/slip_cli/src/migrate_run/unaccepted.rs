//! The readers of an image verify does not accept, for the run they hold
//! back (`spec/landed/migrate/WP-477.md`, "Reporting and stops"). A report:
//! no gate reads it.
use super::{Value, json_obj, json_u64};
use slip_model::Digest;
use slip_verify::run::acceptance::{Acceptance, Reason, Tier};

/// How many readers the list names.
const LISTED: usize = 64;

/// One reader and the first reason.
#[derive(Clone, Debug)]
struct Row {
    main: Vec<u8>,
    observer: Digest,
    state: &'static str,
    reason: Value,
}

#[derive(Clone, Debug, Default)]
pub(super) struct Unaccepted {
    count: usize,
    /// By main file, then by observer.
    rows: Vec<Row>,
}

impl Unaccepted {
    pub fn of(acceptance: Acceptance) -> Self {
        let refused = acceptance.observers.into_iter().filter(|o| o.tier == Tier::NotAccepted);
        let rows: Vec<_> = refused
            .map(|o| Row {
                observer: o.observer,
                state: o.state.name(),
                reason: o.reasons.first().map_or(Value::Null, Reason::to_json),
                main: o.main,
            })
            .collect();
        let mut out = Self { count: rows.len(), rows };
        out.order();
        out
    }

    fn order(&mut self) {
        self.rows.sort_by(|a, b| (&a.main, a.observer).cmp(&(&b.main, b.observer)));
    }

    /// The same with no more rows than a report lists, to be kept.
    pub fn bounded(&self) -> Self {
        let rows = self.rows.iter().take(LISTED).cloned().collect();
        Self { count: self.count, rows }
    }

    /// Takes out a reader that verify cannot decide and the comparison of
    /// what is emitted accepts (WP-794).
    pub fn remove(&mut self, observer: Digest) {
        let before = self.rows.len();
        self.rows.retain(|row| row.observer != observer);
        self.count -= before - self.rows.len();
    }

    /// Says why the comparison of what is emitted does not accept a reader
    /// that verify cannot decide (WP-794).
    pub fn explain(&mut self, observer: Digest, why: &str, first: Option<&String>) {
        for row in self.rows.iter_mut().filter(|row| row.observer == observer) {
            row.reason = emitted("undecided", why, first);
        }
    }

    /// A reader that verify accepts and the comparison of what is emitted
    /// does not (WP-713).
    pub fn add(&mut self, observer: Digest, main: &[u8], refusal: &super::second::Refusal) {
        let reason = emitted("emitted", &refusal.why, refusal.first.as_ref());
        let main = main.to_vec();
        self.rows.push(Row { main, observer, state: "accepted", reason });
        self.count += 1;
        self.order();
    }

    pub fn json(&self) -> Value {
        let listed = self.rows.len().min(LISTED);
        let readers = self.rows[..listed].iter().map(|o| {
            json_obj(vec![
                ("observer", Value::Str(o.observer.to_string())),
                ("main", Value::Str(String::from_utf8_lossy(&o.main).into_owned())),
                ("state", Value::Str(o.state.to_owned())),
                ("reason", o.reason.clone()),
            ])
        });
        json_obj(vec![
            ("count", json_u64(self.count as u64)),
            ("omitted", json_u64((self.count - listed) as u64)),
            ("readers", Value::Array(readers.collect())),
        ])
    }

    /// What the line printed for the run says.
    pub fn line(&self) -> String {
        let first = self.rows.first().map(|o| String::from_utf8_lossy(&o.main));
        first.map_or_else(String::new, |main| {
            format!(", {} reader(s) not accepted, first {main}", self.count)
        })
    }
}

fn emitted(reason: &str, why: &str, first: Option<&String>) -> Value {
    let mut fields =
        vec![("reason", Value::Str(reason.into())), ("detail", Value::Str(why.into()))];
    fields.extend(first.map(|first| ("name", Value::Str(first.clone()))));
    json_obj(fields)
}

#[cfg(test)]
mod tests {
    use super::*;
    use slip_verify::run::State;
    use slip_verify::run::acceptance::ObserverAcceptance;

    fn reader(position: u64, main: &str, id: u8, tier: Tier) -> ObserverAcceptance {
        ObserverAcceptance {
            position,
            observer: Digest([id; 32]),
            main: main.as_bytes().to_vec(),
            state: State::NeverParsed,
            tier,
            reasons: vec![Reason::Residue, Reason::OwnershipPending],
        }
    }

    fn list(observers: Vec<ObserverAcceptance>) -> Unaccepted {
        let (reasons, limits) = (Vec::new(), Vec::new());
        Unaccepted::of(Acceptance { run: Tier::NotAccepted, observers, reasons, limits })
    }

    #[test]
    fn wp571_the_list_of_unaccepted_readers_has_a_bound_and_an_order() {
        // Against the plan's order, and one main file with two commands.
        let mut observers: Vec<_> = (0..70)
            .map(|n| reader(n, &format!("/{:02}.cpp", 99 - n), 9, Tier::NotAccepted))
            .collect();
        observers.push(reader(70, "/30.cpp", 8, Tier::NotAccepted));
        observers.push(reader(71, "/00.cpp", 1, Tier::Strict));
        observers.push(reader(72, "/01.cpp", 1, Tier::ByOutcome));
        let long = list(observers);
        let doc = long.json();
        let n = |key: &str| doc.get(key).and_then(Value::as_u64);
        assert_eq!((n("count"), n("omitted")), (Some(71), Some(7)));
        let rows = doc.get("readers").and_then(Value::as_array).unwrap();
        let text = |row: &Value, key: &str| row.get(key).unwrap().as_str().unwrap().to_owned();
        let named: Vec<_> = rows.iter().map(|r| (text(r, "main"), text(r, "observer"))).collect();
        let [two, one] = [8, 9].map(|id| ("/30.cpp".to_owned(), Digest([id; 32]).to_string()));
        assert_eq!(named[..2], [two, one]);
        assert_eq!((named.len(), named[63].0.as_str()), (64, "/92.cpp"));
        assert!(named.is_sorted());
        assert_eq!(text(rows[0].get("reason").unwrap(), "reason"), "residue");
        assert_eq!(long.line(), ", 71 reader(s) not accepted, first /30.cpp");
        assert_eq!(list(vec![]).line(), "");
    }

    /// WP-794: the reader that is taken out may be one that no report lists,
    /// and what is kept for the report has the right count.
    #[test]
    fn wp794_a_reader_is_taken_out_and_another_is_explained() {
        let readers =
            (0..70).map(|n| reader(n, &format!("/{n:02}.cpp"), n as u8, Tier::NotAccepted));
        let mut all = list(readers.collect());
        all.remove(Digest([69; 32]));
        all.remove(Digest([0; 32]));
        all.remove(Digest([200; 32]));
        all.explain(Digest([1; 32]), "nothing moved", None);
        for list in [&all, &all.bounded()] {
            let doc = list.json();
            let n = |key: &str| doc.get(key).and_then(Value::as_u64);
            assert_eq!((n("count"), n("omitted")), (Some(68), Some(4)));
            let rows = doc.get("readers").and_then(Value::as_array).unwrap();
            assert_eq!(rows.len(), 64);
            let reason = rows[0].get("reason").unwrap();
            assert_eq!(reason.get("detail").and_then(Value::as_str), Some("nothing moved"));
            assert_eq!(list.line(), ", 68 reader(s) not accepted, first /01.cpp");
        }
    }

    #[test]
    fn wp571_the_list_is_that_of_the_withheld_image() {
        use super::super::judge::Driver;
        let readers = |main: &[&str]| {
            list(main.iter().map(|main| reader(0, main, 1, Tier::NotAccepted)).collect())
        };
        let mut driver = Driver::new(true, false);
        let [one, two, accepted, unseen] = [1, 2, 3, 4].map(|n| Digest([n; 32]));
        driver.record(one, false, &readers(&["/a.cpp"]));
        driver.record(two, false, &readers(&["/b.cpp", "/c.cpp"]));
        driver.record(accepted, true, &readers(&[]));
        let line = |id| driver.holding(Some(id)).map(|readers| readers.line());
        assert_eq!(line(one).unwrap(), ", 1 reader(s) not accepted, first /a.cpp");
        assert_eq!(line(two).unwrap(), ", 2 reader(s) not accepted, first /b.cpp");
        assert!(line(accepted).is_none() && line(unseen).is_none());
        assert!(driver.holding(None).is_none());
    }
}
