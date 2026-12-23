//! The readers of a published migration image that have no verdict
//! (`spec/harness.md` §6.6, WP-574).
//!
//! `slip migrate run` publishes an image when its gate rejects no reader. A
//! reader the gate could not judge does not stop it, so the summary lists each
//! one with its reasons. Such a reader is neither accepted nor rejected: its
//! unit counts as `unverified`, also when nothing it reads was edited, and the
//! run prints the total beside its outcomes.

use std::collections::BTreeMap;

use slip_model::json::Value;

use crate::corpus::migrate::UnitOutcome;
use crate::corpus::support_tests::{obj, u64_val};

/// The summary's `no_verdict`: each reader's observer id, with its reasons.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct NoVerdict(BTreeMap<String, Vec<String>>);

impl NoVerdict {
    /// Reads `no_verdict_readers` and `no_verdict`. `None` from a slip without
    /// them, and when no gate read the published image (both null).
    pub fn parse(summary: &Value) -> Result<Option<Self>, String> {
        let bad = |what: &str| Err(format!("migration summary `no_verdict`: {what}"));
        let (total, rows) = match (summary.get("no_verdict_readers"), summary.get("no_verdict")) {
            (None, None) | (Some(Value::Null), Some(Value::Null)) => return Ok(None),
            (Some(total), Some(Value::Array(rows))) => (total.as_u64(), rows),
            _ => return bad("needs a list and its total, or neither"),
        };
        let mut readers = BTreeMap::new();
        for row in rows {
            let observer = row.get("observer").and_then(Value::as_str);
            let reasons: Option<Vec<String>> = row
                .get("reasons")
                .and_then(Value::as_array)
                .and_then(|r| r.iter().map(|r| r.as_str().map(str::to_owned)).collect());
            let (Some(observer), Some(reasons)) = (observer, reasons) else {
                return bad("a row needs an observer and its reasons");
            };
            if reasons.is_empty() || readers.insert(observer.to_owned(), reasons).is_some() {
                return bad("a reader is listed once, with at least one reason");
            }
        }
        if total != Some(readers.len() as u64) {
            return bad("the total is not the length of the list");
        }
        Ok(Some(Self(readers)))
    }

    pub fn total(&self) -> u64 {
        self.0.len() as u64
    }

    pub fn observers(&self) -> impl Iterator<Item = &str> {
        self.0.keys().map(String::as_str)
    }

    /// The reasons `observer` has no verdict for; `None`: it has one.
    pub fn reasons(&self, observer: &str) -> Option<&[String]> {
        self.0.get(observer).map(Vec::as_slice)
    }

    /// How many readers have each reason. A reader can have several.
    pub fn by_reason(&self) -> BTreeMap<&str, u64> {
        let mut counts = BTreeMap::new();
        for reason in self.0.values().flatten() {
            *counts.entry(reason.as_str()).or_default() += 1;
        }
        counts
    }

    pub fn by_reason_json(&self) -> Value {
        obj(self.by_reason().into_iter().map(|(reason, n)| (reason, u64_val(n))).collect())
    }
}

/// The outcome of a unit whose reader has no verdict for `reasons`, given the
/// one its judges and its edits earn. An accepted or unchanged unit becomes
/// `unverified`, also when the independent verify accepted it; every other
/// outcome accepts nothing and stays.
pub fn withhold(
    (outcome, cause): (UnitOutcome, Option<String>),
    reasons: Option<&[String]>,
) -> (UnitOutcome, Option<String>) {
    match (outcome, reasons) {
        (
            UnitOutcome::Verified | UnitOutcome::VerifiedByOutcome | UnitOutcome::Unchanged,
            Some(reasons),
        ) => (UnitOutcome::Unverified, Some(format!("no_verdict:{}", reasons.join(",")))),
        _ => (outcome, cause),
    }
}

/// The `no_verdict=` field of a run's line: `-` when no gate read the image.
pub fn field(total: Option<u64>) -> String {
    total.map_or_else(|| "-".to_owned(), |n| n.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use slip_model::json;

    fn parse(text: &str) -> Result<Option<NoVerdict>, String> {
        NoVerdict::parse(&json::parse(text.as_bytes()).unwrap())
    }

    // spec/harness.md §6.6: the summary's list and total agree, or the run fails.
    #[test]
    fn a_list_needs_its_total_and_its_reasons() {
        assert_eq!(parse("{}"), Ok(None));
        assert_eq!(parse(r#"{"no_verdict_readers":null,"no_verdict":null}"#), Ok(None));
        let none = parse(r#"{"no_verdict_readers":0,"no_verdict":[]}"#).unwrap().unwrap();
        assert_eq!((none.total(), field(Some(none.total()))), (0, "0".to_owned()));
        let two = parse(
            r#"{"no_verdict_readers":2,"no_verdict":[
                {"observer":"a","main":"/a.cpp","reasons":["stale"]},
                {"observer":"b","main":"/b.cpp","reasons":["mismatch","stale"]}]}"#,
        )
        .unwrap()
        .unwrap();
        assert_eq!(two.by_reason(), BTreeMap::from([("mismatch", 1), ("stale", 2)]));
        assert_eq!(two.reasons("b").unwrap(), ["mismatch", "stale"]);
        assert_eq!(two.reasons("c"), None);
        for bad in [
            r#"{"no_verdict_readers":1}"#,
            r#"{"no_verdict":[]}"#,
            r#"{"no_verdict_readers":null,"no_verdict":[]}"#,
            r#"{"no_verdict_readers":1,"no_verdict":[]}"#,
            r#"{"no_verdict_readers":1,"no_verdict":[{"observer":"a","reasons":[]}]}"#,
            r#"{"no_verdict_readers":1,"no_verdict":[{"observer":"a"}]}"#,
            r#"{"no_verdict_readers":2,"no_verdict":[{"observer":"a","reasons":["x"]},
                {"observer":"a","reasons":["x"]}]}"#,
        ] {
            assert!(parse(bad).is_err(), "{bad}");
        }
    }

    // spec/harness.md §6.6: a reader without a verdict is counted in no accepting
    // outcome, and takes nothing away from an outcome that already accepts nothing.
    #[test]
    fn only_an_accepting_outcome_is_withheld() {
        use UnitOutcome::{
            Broken, ClangRejected, Frozen, Indeterminate, Refused, Unchanged, Unjudged, Unverified,
            Verified, VerifiedByOutcome, VerifyRejected, Wrong,
        };
        let stale = ["stale".to_owned()];
        for accepting in [Verified, VerifiedByOutcome, Unchanged] {
            assert_eq!(withhold((accepting, None), None), (accepting, None));
            assert_eq!(
                withhold((accepting, None), Some(&stale)),
                (Unverified, Some("no_verdict:stale".to_owned()))
            );
        }
        for other in [
            Wrong,
            Broken,
            Frozen,
            Refused,
            VerifyRejected,
            ClangRejected,
            Indeterminate,
            Unverified,
            Unjudged,
        ] {
            let own = (other, Some("own".to_owned()));
            assert_eq!(withhold(own.clone(), Some(&stale)), own);
        }
    }
}
