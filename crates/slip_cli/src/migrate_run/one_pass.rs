//! WP-942. The end of `--judged-control` without `--back-out`: one plan is
//! searched. An image of which every reader is accepted is published, and
//! otherwise nothing is (`spec/landed/migrate/WP-942.md`).
use std::path::Path;

use slip_model::migrate::PolicyKind;
use slip_reduce::fold::FoldOutput;

use super::waive::{Accepted, ByTexts};
use super::{Failure, Result, RoundSummary};

/// The stop word, and the `plan_state`, of a run that judged an image and
/// publishes none.
pub(super) const CONFLICTS: &str = "conflicts";

/// The stop word of a search whose image every reader accepts, but in which movers
/// stay for an opening that is not written (WP-980).
pub(super) const NOT_WRITTEN: &str = "opening_not_written";

/// The same of one in which movers stay since they name what a read-only macro writes for
/// one file, and another user of that stays (WP-1123).
pub(super) const MACRO_SPLIT: &str = "macro_locals_split";

/// Whether a run that publishes nothing stopped with `stop` because of what a
/// judgment said. The report of the search keeps that word. A run that judged
/// nothing keeps its own.
pub(super) fn is_conflict(stop: &str) -> bool {
    matches!(
        stop,
        "rejected"
            | "gate_rejected"
            | "budget_exhausted"
            | "regression_without_difference"
            | "reader_retry_disagreed"
            | "readers_worse"
            | "reader_not_accepted"
            | "verify_rejected"
            | NOT_WRITTEN
            | MACRO_SPLIT
    )
}

/// How many of the owned entities moved, and how many the policy file keeps.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct Share {
    moved: usize,
    owned: usize,
    /// Those that stay and that a `stay` line of the policy names.
    pub declared: usize,
}

impl Share {
    pub fn of(fold: &FoldOutput) -> Self {
        let lines = fold.bindings.iter().filter(|b| b.entry.kind == PolicyKind::Stay);
        let named: std::collections::BTreeSet<_> = lines.flat_map(|b| &b.units).collect();
        Self {
            moved: fold.mover_units.len(),
            owned: fold.mover_units.len() + fold.stayer_units.len(),
            declared: fold.stayer_units.iter().filter(|unit| named.contains(unit)).count(),
        }
    }

    /// The first line of a run that publishes, with the readers that only the
    /// steps file accepts: those of its `waive` lines (WP-952), and those of the line
    /// `waive-class name-text`, if it has that (WP-963). Before the latter are the
    /// `overruled` ones, which verify's records refuse and the outcome digest accepts
    /// (WP-979), if there are any. After it are the readers with a `spelled` text, if
    /// there are any (WP-982).
    pub fn line(
        self,
        waived: Option<&Accepted>,
        overruled: usize,
        [name_text, spelled]: [Option<ByTexts<'_>>; 2],
    ) -> String {
        let Self { moved, owned, declared } = self;
        let readers = waived.map_or(0, Accepted::by_item);
        let over = match overruled {
            0 => String::new(),
            n => format!(", records_overruled {n}"),
        };
        let counts = [name_text, spelled].into_iter().flatten().filter_map(ByTexts::count);
        let more = counts.fold(String::new(), |more, count| more + ", " + &count);
        format!("moved {moved}/{owned}, declared stays {declared}, waived {readers}{over}{more}")
    }

    /// The `plan_state` of a run that stopped with `stop`. `state` is the one of
    /// a run that may hold units back. What stays without a `stay` line, for a
    /// rule of the plan, leaves a published run `partial`.
    pub fn plan_state(self, stop: &str, state: &'static str) -> &'static str {
        match state {
            _ if stop == CONFLICTS => CONFLICTS,
            "complete" if self.declared > 0 => "declared_partial",
            "complete" if self.moved < self.owned => "partial",
            _ => state,
        }
    }
}

/// Removes the output of an earlier run, which this one does not replace.
pub(super) fn remove_stale(file: &Path) -> Result<()> {
    if !file.symlink_metadata().is_ok_and(|m| m.is_file()) {
        return Ok(());
    }
    std::fs::remove_file(file)
        .map_err(|e| Failure::Input(format!("migrate run: cannot remove {}: {e}", file.display())))
}

/// The last line of a run that stops with [`CONFLICTS`]: where the causes are.
pub(super) fn causes_line(rounds: &[RoundSummary], summary: Option<&Path>) -> String {
    let last = rounds.len().saturating_sub(1);
    let report = rounds.last().and_then(|r| r.ladder_report.as_ref());
    let listed = report.and_then(|r| r.get("judged_control")?.get("unpublished")).is_some();
    let place = if listed {
        format!("rounds[{last}].site_ladders.judged_control.unpublished")
    } else {
        format!("rounds[{last}]")
    };
    let file = summary.map_or_else(
        || "the summary, which `--summary <file>` writes".to_owned(),
        |file| file.display().to_string(),
    );
    format!("{CONFLICTS}: nothing is published; the causes are in `{place}` of {file}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wp942_the_state_says_who_kept_what_stays() {
        let share = |moved, owned, declared| Share { moved, owned, declared };
        let cases = [
            (share(3, 3, 0), "refusal_free", "complete", "complete"),
            (share(2, 3, 1), "refusal_free", "complete", "declared_partial"),
            (share(2, 3, 0), "refusal_free", "complete", "partial"),
            (share(0, 3, 0), CONFLICTS, "incomplete", CONFLICTS),
            (share(0, 3, 1), CONFLICTS, "incomplete", CONFLICTS),
            (share(0, 3, 0), "pass_abandoned", "incomplete", "incomplete"),
        ];
        for (share, stop, before, state) in cases {
            assert_eq!(share.plan_state(stop, before), state, "{share:?} {stop}");
        }
        assert_eq!(
            share(2, 3, 1).line(None, 0, [None; 2]),
            "moved 2/3, declared stays 1, waived 0"
        );
        assert_eq!(
            share(2, 3, 1).line(None, 4, [None; 2]),
            "moved 2/3, declared stays 1, waived 0, records_overruled 4"
        );
    }

    #[test]
    fn wp942_only_what_a_judgment_said_is_a_conflict() {
        for stop in [
            "rejected",
            "gate_rejected",
            "budget_exhausted",
            "readers_worse",
            "reader_not_accepted",
        ] {
            assert!(is_conflict(stop), "{stop}");
        }
        assert!(is_conflict(NOT_WRITTEN));
        assert!(is_conflict(MACRO_SPLIT));
        for stop in ["base_verified", "pass_abandoned", "incomplete_verification", "fold_error"] {
            assert!(!is_conflict(stop), "{stop}");
        }
    }
}
