//! The judgement of a candidate (`spec/edits.md` §8.6, `spec/verify.md`
//! §7.4): the patch `slip` wrote with `--candidate-patch` is built and
//! tested whatever the result's state, and each consumer (`corpus script`,
//! `corpus rename`) counts its run as one of four outcomes. Acceptance is
//! the result's, never this module's: a run that passes does not make a
//! candidate accepted, and a run that fails does not refuse one.

use slip_model::json::Value;

/// The words that open the end of `slip`'s line `candidate patch <file>:
/// <words>` for a candidate of an accepted result; any other words are a
/// candidate that is NOT accepted.
pub const ACCEPTED: &str = "accepted ";

/// Whether `slip`'s output names a candidate patch, and whether it is of
/// an accepted result: `None` when no `candidate patch` line was printed.
pub fn accepted_in(stdout: &str) -> Option<bool> {
    stdout.lines().find_map(|l| {
        let rest = l.strip_prefix("candidate patch ")?;
        let (_, words) = rest.rsplit_once(": ")?;
        Some(words.starts_with(ACCEPTED))
    })
}

/// The four outcomes of a candidate built and tested.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Judged {
    /// Accepted, and the build and the tests pass.
    Right,
    /// Accepted, and the build or the tests fail: `wrong`.
    Wrong,
    /// Not accepted, and the build and the tests pass: a false refusal.
    FalseRefusal,
    /// Not accepted, and the build or the tests fail.
    Refused,
}

impl Judged {
    /// The judgement of a candidate `accepted` or not whose build and
    /// tests `passed` or not.
    pub fn of(accepted: bool, passed: bool) -> Judged {
        match (accepted, passed) {
            (true, true) => Judged::Right,
            (true, false) => Judged::Wrong,
            (false, true) => Judged::FalseRefusal,
            (false, false) => Judged::Refused,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Judged::Right => "right",
            Judged::Wrong => "wrong",
            Judged::FalseRefusal => "false_refusal",
            Judged::Refused => "refused",
        }
    }
}

/// The line a consumer prints: `candidate: <accepted or NOT accepted>
/// (state <s>); <what ran> <pass or FAIL>: wrong <n>, false refusals <n>`.
/// `judged` is `None` when nothing was built (no patch, no clean baseline,
/// `--build` not given): nothing is counted.
pub fn line(accepted: bool, state: &str, ran: &str, judged: Option<Judged>) -> String {
    let a = if accepted { "accepted" } else { "NOT accepted" };
    match judged {
        None => format!("candidate: {a} (state {state}); not built: nothing counted"),
        Some(j) => {
            let passed = matches!(j, Judged::Right | Judged::FalseRefusal);
            format!(
                "candidate: {a} (state {state}); {ran} {}: wrong {}, false refusals {}",
                if passed { "pass" } else { "FAIL" },
                u64::from(j == Judged::Wrong),
                u64::from(j == Judged::FalseRefusal)
            )
        }
    }
}

/// The result document's `candidate` member: `accepted`, `judged` (a name
/// of [`Judged`], or null when nothing was built), and this consumer's
/// counts `wrong` and `false_refusals` (0 or 1 each).
pub fn json(accepted: bool, judged: Option<Judged>) -> Value {
    let n = |b: bool| Value::Int(i128::from(b));
    Value::Object(vec![
        ("accepted".to_owned(), Value::Bool(accepted)),
        ("judged".to_owned(), judged.map_or(Value::Null, |j| Value::Str(j.name().to_owned()))),
        ("wrong".to_owned(), n(judged == Some(Judged::Wrong))),
        ("false_refusals".to_owned(), n(judged == Some(Judged::FalseRefusal))),
    ])
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The four outcomes, and the counts each gives: `wrong` only for an
    /// accepted candidate that fails, a false refusal only for a candidate
    /// not accepted that passes.
    #[test]
    fn the_four_outcomes_and_their_counts() {
        assert_eq!(Judged::of(true, true), Judged::Right);
        assert_eq!(Judged::of(true, false), Judged::Wrong);
        assert_eq!(Judged::of(false, true), Judged::FalseRefusal);
        assert_eq!(Judged::of(false, false), Judged::Refused);
        assert_eq!(
            line(true, "verified", "build and tests", Some(Judged::Wrong)),
            "candidate: accepted (state verified); build and tests FAIL: wrong 1, false refusals 0"
        );
        assert_eq!(
            line(false, "not_verified", "build", Some(Judged::FalseRefusal)),
            "candidate: NOT accepted (state not_verified); build pass: wrong 0, false refusals 1"
        );
        assert_eq!(
            line(false, "refused", "build", None),
            "candidate: NOT accepted (state refused); not built: nothing counted"
        );
        let j = slip_model::json::write_compact(&json(false, Some(Judged::FalseRefusal))).unwrap();
        assert_eq!(
            j,
            r#"{"accepted":false,"judged":"false_refusal","wrong":0,"false_refusals":1}"#
        );
        let j = slip_model::json::write_compact(&json(true, None)).unwrap();
        assert_eq!(j, r#"{"accepted":true,"judged":null,"wrong":0,"false_refusals":0}"#);
    }

    /// `slip`'s candidate line, accepted or not; a file name with `: ` in
    /// it does not change the words.
    #[test]
    fn the_candidate_line_says_whether_it_is_accepted() {
        let accepted = "state verified\ncandidate patch /w/c.patch: accepted (state verified)\n";
        assert_eq!(accepted_in(accepted), Some(true));
        let not = "candidate patch /w/a: b.patch: NOT accepted (state not_verified); the build \
                   and the tests judge it\n";
        assert_eq!(accepted_in(not), Some(false));
        assert_eq!(accepted_in("state refused\n"), None);
    }
}
