//! WP-952. The steps file: the policy, and what else was decided for a run
//! (`spec/landed/migrate/WP-952.md`). Here is what is asked of it before a
//! judgment; `renames` and `waive` have the rest.
use std::path::Path;

use slip_model::migrate::{ClassWaiver, RenameStep, Steps};

use super::{Failure, Result};
use crate::args::{DigestUse, MigrateRunArgs};

/// The steps file at `path`, or one without a line.
pub(crate) fn read(path: Option<&Path>) -> Result<Steps> {
    let Some(path) = path else { return Ok(Steps::default()) };
    let text = std::fs::read_to_string(path)
        .map_err(|e| Failure::Input(format!("{}: {e}", path.display())))?;
    parse(&text)
}

pub(super) fn parse(text: &str) -> Result<Steps> {
    Steps::parse(text).map_err(|e| Failure::Input(e.to_string()))
}

/// Whether the run can check or apply every line. Only the judged control writes
/// the list that the waivers name, and it is of one plan and one pass. No run can
/// apply `accept-change`.
pub(super) fn fits(steps: &Steps, a: &MigrateRunArgs) -> Result<()> {
    if let Some(change) = steps.waivers.iter().find(|line| line.differs) {
        return Err(Failure::Input(format!(
            "migrate run: `accept-change` in line {} of the steps file is not available: \
             accepting a change needs a judge that answers per entity; this tool has none yet; \
             nothing is published",
            change.line
        )));
    }
    let line = steps.renames.iter().map(|r| (r.line, "rename"));
    let line = line.chain(steps.waivers.iter().map(|w| (w.line, w.directive())));
    let class = steps.name_text.as_ref().map(|class| (class.line, ClassWaiver::DIRECTIVE));
    let line = line.chain(class).min();
    let waives = class.is_some() || !steps.waivers.is_empty();
    let Some((mut line, mut word)) = line else { return Ok(()) };
    let why = if !a.judged_control {
        "needs `--judged-control`"
    } else if a.back_out && waives {
        "is not for a run with `--back-out`"
    } else if a.passes > 1 && waives {
        "is not for a run with more than one of `--passes`"
    } else if let Some(class) = class.filter(|_| a.outcome_digest == DigestUse::Off) {
        (line, word) = class;
        "needs the outcome digest, `--outcome-digest first` or `only`: nothing else tells a string \
         that is made from a name"
    } else {
        return Ok(());
    };
    Err(Failure::Input(format!("migrate run: `{word}` in line {line} of the steps file {why}")))
}

/// What the output and the summary say of a rename that was done.
pub(super) fn checked(step: &RenameStep) -> String {
    let kind = step.kind.map_or_else(String::new, |kind| format!(" {}", kind.name()));
    format!("rename {} {}{kind}", step.from, step.to)
}
