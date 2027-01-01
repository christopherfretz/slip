//! `expected.tsv`: one row per case (`spec/landed/harness/WP-1124.md` §2).

use std::collections::BTreeSet;
use std::path::Path;

/// How a run ends on a case.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Expected {
    Published,
    /// Exit status 0 and an empty patch.
    Nothing,
    /// Nothing is published, and the list of conflicts begins with this item.
    List {
        /// `<label> <class> (<finding>)`, as `conflicts.txt` has it.
        item: String,
        /// The kind of the first step that the item proposes.
        step: Option<String>,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Row {
    pub id: String,
    pub standard: String,
    pub flags: Vec<String>,
    /// `--judge-rounds`.
    pub rounds: u32,
    /// What the host must have, and a run without it is skipped.
    pub needs: Option<String>,
    pub expected: Expected,
}

const HEADER: &str = "id\tstandard\tflags\trounds\tneeds\tend\titem\tstep\tstatus";

/// The rows, in order. Any row that does not say all it has to is an error.
pub fn parse(text: &str) -> Result<Vec<Row>, String> {
    let mut lines = text.lines().enumerate().filter(|(_, line)| !line.starts_with('#'));
    if lines.next().map(|(_, line)| line) != Some(HEADER) {
        return Err(format!("the first line has to be `{}`", HEADER.replace('\t', " ")));
    }
    let mut rows = Vec::new();
    for (n, line) in lines {
        rows.push(row(line).map_err(|why| format!("line {}: {why}", n + 1))?);
    }
    Ok(rows)
}

fn row(line: &str) -> Result<Row, String> {
    let fields: Vec<_> = line.split('\t').collect();
    let &[id, standard, flags, rounds, needs, end, item, step, status] = &fields[..] else {
        return Err(format!("{} fields, not 9", fields.len()));
    };
    if fields.iter().any(|field| field.is_empty() || field.trim() != *field) {
        return Err("an empty field or one with spaces around it: write `-` for none".to_owned());
    }
    if !id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_') {
        return Err(format!("`{id}` is no id"));
    }
    let some = |field: &str| (field != "-").then(|| field.to_owned());
    let expected = match (end, some(item), step) {
        ("published", None, "-") => Expected::Published,
        ("nothing", None, "-") => Expected::Nothing,
        ("list", Some(item), step) => {
            let step =
                step.strip_prefix("step:").ok_or("a list has `step:<kind>` or `step:none`")?;
            Expected::List { item, step: (step != "none").then(|| step.to_owned()) }
        }
        _ => return Err(format!("`{end}` with the item `{item}` and the step `{step}`")),
    };
    check_status(status, &expected)?;
    Ok(Row {
        id: id.to_owned(),
        standard: standard.to_owned(),
        flags: some(flags).iter().flat_map(|all| all.split(' ')).map(str::to_owned).collect(),
        rounds: rounds.parse().map_err(|_| format!("`{rounds}` is no number of rounds"))?,
        needs: some(needs),
        expected,
    })
}

/// A list says why it is the end of its case.
fn check_status(status: &str, expected: &Expected) -> Result<(), String> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let Expected::List { step, .. } = expected else {
        return if status == "ok" {
            Ok(())
        } else {
            Err(format!("the status of a run that ends well is `ok`, not `{status}`"))
        };
    };
    let good = match status.split_once(':') {
        None => status == "decision" && step.is_some(),
        Some(("limit", file)) => file.starts_with("spec/") && root.join(file).is_file(),
        Some(("owed", owner)) => {
            owner == "unassigned"
                || owner
                    .strip_prefix("WP-")
                    .is_some_and(|n| n.len() >= 3 && n.bytes().all(|b| b.is_ascii_digit()))
        }
        Some(_) => false,
    };
    if good {
        return Ok(());
    }
    Err(format!(
        "`{status}` is no status of a list: `decision` (the item has a step), \
         `limit:<spec file>`, `owed:WP-<n>` or `owed:unassigned`"
    ))
}

/// Each directory has one row, each row a directory, and there is at least one.
pub fn agree(rows: &[String], dirs: &[String]) -> Result<(), String> {
    let mut wrong = Vec::new();
    let (named, there): (BTreeSet<_>, BTreeSet<_>) = (rows.iter().collect(), dirs.iter().collect());
    if rows.is_empty() || dirs.is_empty() {
        wrong.push("the suite is empty".to_owned());
    }
    if named.len() != rows.len() {
        wrong.push("two rows have one id".to_owned());
    }
    wrong.extend(there.difference(&named).map(|id| format!("cases/{id} has no row")));
    wrong.extend(named.difference(&there).map(|id| format!("the row {id} has no directory")));
    if wrong.is_empty() { Ok(()) } else { Err(wrong.join("; ")) }
}
