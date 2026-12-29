//! WP-952. The steps file: the policy, and what else was decided for a run
//! (`spec/landed/migrate/WP-952.md`). Here is what is asked of it before a
//! judgment; `waive` has the rest.
use std::path::Path;

use slip_model::keys::KeyKind;
use slip_model::migrate::{RenameKind, RenameStep, Steps};
use slip_reduce::fold::Physical;

use super::{Failure, Result};
use crate::args::{MigrateRunArgs, PlanSource};

/// The steps file at `path`, or one without a line.
pub(crate) fn read(path: Option<&Path>) -> Result<Steps> {
    let Some(path) = path else { return Ok(Steps::default()) };
    let text = std::fs::read_to_string(path)
        .map_err(|e| Failure::Input(format!("{}: {e}", path.display())))?;
    Steps::parse(&text).map_err(|e| Failure::Input(e.to_string()))
}

/// Whether the run can check or apply every line. Only the judged control writes
/// the list that the waivers name, and it is of one plan and one pass.
pub(super) fn fits(steps: &Steps, a: &MigrateRunArgs) -> Result<()> {
    let line = steps.renames.iter().map(|r| (r.line, "rename"));
    let line = line.chain(steps.waivers.iter().map(|w| (w.line, w.directive()))).min();
    let Some((line, word)) = line else { return Ok(()) };
    let why = if !a.judged_control {
        "needs `--judged-control`"
    } else if a.back_out && !steps.waivers.is_empty() {
        "is not for a run with `--back-out`"
    } else if a.passes > 1 && !steps.waivers.is_empty() {
        "is not for a run with more than one of `--passes`"
    } else {
        return Ok(());
    };
    Err(Failure::Input(format!("migrate run: `{word}` in line {line} of the steps file {why}")))
}

/// Whether `label`, a name as a report writes it, is that of `name`: the
/// parameters or the arguments of a template can follow.
fn is_of(label: &str, name: &str) -> bool {
    label.strip_prefix(name).is_some_and(|rest| rest.is_empty() || rest.starts_with(['(', '<']))
}

/// The error for the first rename that was not done: the command that does it.
pub(super) fn check_renames(
    renames: &[RenameStep],
    names: &Physical,
    a: &MigrateRunArgs,
) -> Result<()> {
    for step in renames {
        let kind = |kind: KeyKind| step.kind.is_none_or(|asked| asked.has(kind));
        let there =
            |name: &str| names.owned_names().any(|(k, label)| kind(k) && is_of(label, name));
        let scope = step.from.rsplit_once("::").map_or("", |(scope, _)| scope);
        let new = if scope.is_empty() { step.to.clone() } else { format!("{scope}::{}", step.to) };
        let why = if there(&step.from) {
            format!("`{}` is still there", step.from)
        } else if !there(&new) {
            format!("there is no `{new}`")
        } else {
            continue;
        };
        return Err(Failure::Input(format!(
            "migrate run: `rename` in line {} of the steps file is not applied: {why}; run\n{}",
            step.line,
            command(step, a)
        )));
    }
    Ok(())
}

/// What the output and the summary say of a rename that was done.
pub(super) fn checked(step: &RenameStep) -> String {
    let kind = step.kind.map_or_else(String::new, |kind| format!(" {}", kind.name()));
    format!("rename {} {}{kind}", step.from, step.to)
}

/// The command that does `step`, with the database, the files and the store of
/// the run. `slip rename` has a `--kind` for functions and variables alone.
fn command(step: &RenameStep, a: &MigrateRunArgs) -> String {
    let mut words: Vec<String> =
        ["slip", "rename", "--from", &step.from, "--to", &step.to].map(str::to_owned).to_vec();
    let mut add = |flag: &str, value: String| words.extend([flag.to_owned(), quoted(&value)]);
    match step.kind {
        Some(kind @ (RenameKind::Function | RenameKind::Variable)) => {
            add("--kind", kind.name().to_owned());
        }
        Some(RenameKind::Class) | None => {}
    }
    match &a.source {
        PlanSource::Plan(plan) => add("--plan", plan.to_string_lossy().into_owned()),
        PlanSource::Db(dbs) => {
            for db in dbs {
                let path = db.path.display();
                add(
                    "--db",
                    db.name.as_ref().map_or_else(|| path.to_string(), |n| format!("{n}={path}")),
                );
            }
        }
    }
    for (flag, paths) in
        [("--owned", &a.owned), ("--readonly", &a.readonly), ("--rebuilt", &a.rebuilt)]
    {
        for path in paths {
            add(flag, path.display().to_string());
        }
    }
    add("--store", a.run.store.display().to_string());
    words.push("--write".to_owned());
    words.join(" ")
}

/// `word` for a shell.
fn quoted(word: &str) -> String {
    let plain = |c: char| c.is_ascii_alphanumeric() || "/._-+=:,@%".contains(c);
    if !word.is_empty() && word.chars().all(plain) {
        return word.to_owned();
    }
    format!("'{}'", word.replace('\'', "'\\''"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wp952_a_word_of_the_command_is_one_word_for_a_shell() {
        for (word, want) in [
            ("/a/b-1.json", "/a/b-1.json"),
            ("a=/b", "a=/b"),
            ("", "''"),
            ("/a b", "'/a b'"),
            ("it's $(x)", "'it'\\''s $(x)'"),
        ] {
            assert_eq!(quoted(word), want);
        }
    }

    #[test]
    fn wp952_a_label_is_of_a_name_with_its_parameters() {
        for label in ["old::f", "old::f(int)", "old::f<int>"] {
            assert!(is_of(label, "old::f"), "{label}");
        }
        for label in ["old::f2", "old::f::g", "very::old::f", "old"] {
            assert!(!is_of(label, "old::f"), "{label}");
        }
    }
}
