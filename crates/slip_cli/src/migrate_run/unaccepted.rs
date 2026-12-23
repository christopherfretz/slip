//! The readers of an image verify does not accept, for the run they hold
//! back (`spec/landed/migrate/WP-477.md`, "Reporting and stops"). A report:
//! no gate reads it.
use super::{Value, json_obj, json_u64};
use slip_verify::run::acceptance::{Acceptance, ObserverAcceptance, Reason, Tier};

/// How many readers the list names.
const LISTED: usize = 64;

#[derive(Clone, Debug, Default)]
pub(super) struct Unaccepted {
    count: usize,
    /// The first by main file, then by observer.
    listed: Vec<ObserverAcceptance>,
}

impl Unaccepted {
    pub fn of(acceptance: Acceptance) -> Self {
        let mut listed = acceptance.observers;
        listed.retain(|o| o.tier == Tier::NotAccepted);
        let count = listed.len();
        listed.sort_by(|a, b| (&a.main, a.observer).cmp(&(&b.main, b.observer)));
        listed.truncate(LISTED);
        Self { count, listed }
    }

    pub fn json(&self) -> Value {
        let readers = self.listed.iter().map(|o| {
            json_obj(vec![
                ("observer", Value::Str(o.observer.to_string())),
                ("main", Value::Str(String::from_utf8_lossy(&o.main).into_owned())),
                ("state", Value::Str(o.state.name().to_owned())),
                ("reason", o.reasons.first().map_or(Value::Null, Reason::to_json)),
            ])
        });
        json_obj(vec![
            ("count", json_u64(self.count as u64)),
            ("omitted", json_u64((self.count - self.listed.len()) as u64)),
            ("readers", Value::Array(readers.collect())),
        ])
    }

    /// What the line printed for the run says.
    pub fn line(&self) -> String {
        let first = self.listed.first().map(|o| String::from_utf8_lossy(&o.main));
        first.map_or_else(String::new, |main| {
            format!(", {} reader(s) not accepted, first {main}", self.count)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use slip_model::Digest;
    use slip_verify::run::State;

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

    #[test]
    fn wp571_the_list_is_that_of_the_withheld_image() {
        use super::super::{judge::Driver, publication::Verdict};
        let verdict = |main: &[&str]| {
            let readers = main.iter().map(|main| reader(0, main, 1, Tier::NotAccepted));
            Verdict { unaccepted: list(readers.collect()), ..Verdict::default() }
        };
        let mut driver = Driver::new(true);
        let [one, two, accepted, unseen] = [1, 2, 3, 4].map(|n| Digest([n; 32]));
        driver.observe(one, &verdict(&["/a.cpp"]));
        driver.observe(two, &verdict(&["/b.cpp", "/c.cpp"]));
        driver.observe(accepted, &Verdict { all_accepted: true, ..Verdict::default() });
        let line = |id| driver.holding(Some(id)).map(|readers| readers.line());
        assert_eq!(line(one).unwrap(), ", 1 reader(s) not accepted, first /a.cpp");
        assert_eq!(line(two).unwrap(), ", 2 reader(s) not accepted, first /b.cpp");
        assert!(line(accepted).is_none() && line(unseen).is_none());
        assert!(driver.holding(None).is_none());
    }
}
