//! The judgement of a candidate (`spec/edits.md` §8.6, `spec/verify.md`
//! §7.4): the patch `slip` wrote with `--candidate-patch` is built and
//! tested whatever the result's state, and each consumer (`corpus script`,
//! `corpus rename`) counts its run as one of the outcomes of [`Judged`].
//! The tests are recorded as `passed`, `failed` or `not_run`, never left
//! out: a build alone is no judgement of a candidate that builds. Acceptance is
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

/// What one step of a candidate's judgement did: the build, or the tests.
/// Recorded as one of three words, never left out: a candidate built and
/// not tested says `not_run` for its tests.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ran {
    Passed,
    Failed,
    NotRun,
}

impl Ran {
    pub fn name(self) -> &'static str {
        match self {
            Ran::Passed => "passed",
            Ran::Failed => "failed",
            Ran::NotRun => "not_run",
        }
    }

    /// `passed` or `failed`.
    pub fn of(passed: bool) -> Ran {
        if passed { Ran::Passed } else { Ran::Failed }
    }
}

/// The outcomes of a candidate built (and tested, where the consumer has
/// tests). A build alone judges only a failure: a candidate that builds
/// and was not tested is neither right nor a false refusal.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Judged {
    /// Accepted; it builds and the tests pass.
    Right,
    /// Accepted, and the build or the tests fail: `wrong`.
    Wrong,
    /// Accepted; it builds and no test ran.
    AcceptedBuildsUntested,
    /// Not accepted; it builds and the tests pass: a false refusal.
    FalseRefusal,
    /// Not accepted; it builds and no test ran.
    RefusedBuildsUntested,
    /// Not accepted, and the build or the tests fail.
    Refused,
}

impl Judged {
    /// The judgement of a candidate `accepted` or not, by its `build` and
    /// its `tests` (`not_run` when the build failed). `None` when the
    /// build did not run: nothing is judged.
    pub fn of(accepted: bool, build: Ran, tests: Ran) -> Option<Judged> {
        let failed = build == Ran::Failed || tests == Ran::Failed;
        Some(match (accepted, build, tests) {
            (_, Ran::NotRun, _) => return None,
            (true, _, _) if failed => Judged::Wrong,
            (false, _, _) if failed => Judged::Refused,
            (true, _, Ran::Passed) => Judged::Right,
            (true, _, _) => Judged::AcceptedBuildsUntested,
            (false, _, Ran::Passed) => Judged::FalseRefusal,
            (false, _, _) => Judged::RefusedBuildsUntested,
        })
    }

    pub fn name(self) -> &'static str {
        match self {
            Judged::Right => "right",
            Judged::Wrong => "wrong",
            Judged::AcceptedBuildsUntested => "accepted_builds_untested",
            Judged::FalseRefusal => "false_refusal",
            Judged::RefusedBuildsUntested => "refused_builds_untested",
            Judged::Refused => "refused",
        }
    }
}

/// The counts a consumer prints and writes, each 0 or 1 for one run, in
/// this order.
const COUNTS: [(&str, &str, Judged); 4] = [
    ("wrong", "wrong", Judged::Wrong),
    ("false_refusals", "false refusals", Judged::FalseRefusal),
    ("accepted_builds_untested", "accepted builds untested", Judged::AcceptedBuildsUntested),
    ("refused_builds_untested", "refused builds untested", Judged::RefusedBuildsUntested),
];

/// The line a consumer prints: `candidate: <accepted or NOT accepted>
/// (state <s>); build <b>, tests <t>: wrong <n>, false refusals <n>,
/// accepted builds untested <n>, refused builds untested <n>`, with `<b>`
/// and `<t>` the words of [`Ran`]. When the build did not run (no patch,
/// no clean baseline, `--build` not given) nothing is counted and the line
/// says so.
pub fn line(accepted: bool, state: &str, build: Ran, tests: Ran) -> String {
    let a = if accepted { "accepted" } else { "NOT accepted" };
    match Judged::of(accepted, build, tests) {
        None => format!("candidate: {a} (state {state}); not built: nothing counted"),
        Some(j) => {
            let counts: Vec<String> = COUNTS
                .iter()
                .map(|(_, words, k)| format!("{words} {}", u64::from(j == *k)))
                .collect();
            format!(
                "candidate: {a} (state {state}); build {}, tests {}: {}",
                build.name(),
                tests.name(),
                counts.join(", ")
            )
        }
    }
}

/// The result document's `candidate` member: `accepted`, `build` and
/// `tests` (the words of [`Ran`], always present), `judged` (a name of
/// [`Judged`], or null when the build did not run), and this run's counts
/// `wrong`, `false_refusals`, `accepted_builds_untested` and
/// `refused_builds_untested` (0 or 1 each).
pub fn json(accepted: bool, build: Ran, tests: Ran) -> Value {
    let judged = Judged::of(accepted, build, tests);
    let mut members = vec![
        ("accepted".to_owned(), Value::Bool(accepted)),
        ("build".to_owned(), Value::Str(build.name().to_owned())),
        ("tests".to_owned(), Value::Str(tests.name().to_owned())),
        ("judged".to_owned(), judged.map_or(Value::Null, |j| Value::Str(j.name().to_owned()))),
    ];
    for (key, _, k) in COUNTS {
        members.push((key.to_owned(), Value::Int(i128::from(judged == Some(k)))));
    }
    Value::Object(members)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The outcomes and the counts each gives: `wrong` for an accepted
    /// candidate whose build or tests fail; a false refusal only for a
    /// candidate not accepted whose tests ran and passed; a candidate that
    /// builds and was not tested is counted apart, never as right or as a
    /// false refusal.
    #[test]
    fn the_outcomes_and_their_counts() {
        use Ran::{Failed, NotRun, Passed};
        assert_eq!(Judged::of(true, Passed, Passed), Some(Judged::Right));
        assert_eq!(Judged::of(true, Failed, NotRun), Some(Judged::Wrong));
        assert_eq!(Judged::of(true, Passed, Failed), Some(Judged::Wrong));
        assert_eq!(Judged::of(true, Passed, NotRun), Some(Judged::AcceptedBuildsUntested));
        assert_eq!(Judged::of(false, Passed, Passed), Some(Judged::FalseRefusal));
        assert_eq!(Judged::of(false, Passed, NotRun), Some(Judged::RefusedBuildsUntested));
        assert_eq!(Judged::of(false, Passed, Failed), Some(Judged::Refused));
        assert_eq!(Judged::of(false, Failed, NotRun), Some(Judged::Refused));
        assert_eq!(Judged::of(true, NotRun, NotRun), None);
        assert_eq!(
            line(true, "verified", Passed, Failed),
            "candidate: accepted (state verified); build passed, tests failed: wrong 1, false \
             refusals 0, accepted builds untested 0, refused builds untested 0"
        );
        assert_eq!(
            line(false, "not_verified", Passed, Passed),
            "candidate: NOT accepted (state not_verified); build passed, tests passed: wrong 0, \
             false refusals 1, accepted builds untested 0, refused builds untested 0"
        );
        assert_eq!(
            line(false, "not_verified", Passed, NotRun),
            "candidate: NOT accepted (state not_verified); build passed, tests not_run: wrong 0, \
             false refusals 0, accepted builds untested 0, refused builds untested 1"
        );
        assert_eq!(
            line(false, "refused", NotRun, NotRun),
            "candidate: NOT accepted (state refused); not built: nothing counted"
        );
        let j = slip_model::json::write_compact(&json(false, Passed, NotRun)).unwrap();
        assert_eq!(
            j,
            r#"{"accepted":false,"build":"passed","tests":"not_run","judged":"refused_builds_untested","wrong":0,"false_refusals":0,"accepted_builds_untested":0,"refused_builds_untested":1}"#
        );
        let j = slip_model::json::write_compact(&json(true, NotRun, NotRun)).unwrap();
        assert_eq!(
            j,
            r#"{"accepted":true,"build":"not_run","tests":"not_run","judged":null,"wrong":0,"false_refusals":0,"accepted_builds_untested":0,"refused_builds_untested":0}"#
        );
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
