//! The reviewed inventory of direct process constructors (spec/harness.md §3.2).

use std::collections::BTreeMap;
use std::path::Path;

use super::Violation;
use super::rust_tokens::tokens;
use crate::repo::Repo;

const LINT: &str = "spawn-census";
const CENSUS: &str = "xtask/spawn-census.txt";

fn inventoried(path: &str) -> bool {
    Path::new(path).extension().is_some_and(|ext| ext == "rs")
        && (path.starts_with("xtask/src/")
            || path.starts_with("tests/common/")
            || path
                .strip_prefix("crates/")
                .and_then(|rest| rest.split_once('/'))
                .is_some_and(|(_, inside)| inside.starts_with("src/")))
}

fn census<'a>(text: &'a str, out: &mut Vec<Violation>) -> BTreeMap<&'a str, usize> {
    let mut counts = BTreeMap::new();
    let mut previous = "";
    for (i, line) in text.lines().enumerate() {
        let row = line.split_once('#').map_or(line, |(row, _)| row);
        let mut fields = row.split_whitespace();
        let Some(path) = fields.next() else { continue };
        let count = fields.next().and_then(|n| n.parse::<usize>().ok()).filter(|&n| n > 0);
        let kind = fields.next();
        if let Some(count) = count
            && matches!(kind, Some("oracle" | "build" | "subject" | "gate"))
            && fields.next().is_none()
            && inventoried(path)
            && path > previous
        {
            counts.insert(path, count);
            previous = path;
        } else {
            out.push(Violation::new(
                CENSUS,
                Some(i + 1),
                LINT,
                "expected a unique, sorted row of the form `<path> <count> <kind>`",
            ));
        }
    }
    counts
}

/// `spawn-census`.
pub fn check(repo: &Repo) -> Vec<Violation> {
    let mut out = Vec::new();
    let Some(text) = repo.is_file(CENSUS).then(|| repo.read(CENSUS)).flatten() else {
        out.push(Violation::new(CENSUS, None, LINT, "the process constructor census is missing"));
        return out;
    };
    let mut counts = census(&text, &mut out);
    for path in repo.files().filter(|path| inventoried(path)) {
        let expected = counts.remove(path).unwrap_or(0);
        let Some(source) = repo.read(path) else {
            out.push(Violation::new(path, None, LINT, "cannot read process constructor source"));
            continue;
        };
        let actual = tokens(&source)
            .windows(3)
            .filter(|run| run.iter().map(|t| t.text).eq(["Command", "::", "new"]))
            .count();
        if actual != expected {
            out.push(mismatch(path, actual, expected));
        }
    }
    out.extend(counts.into_iter().map(|(path, expected)| mismatch(path, 0, expected)));
    out
}

fn mismatch(path: &str, actual: usize, expected: usize) -> Violation {
    Violation::new(
        path,
        None,
        LINT,
        format!("{actual} process constructor(s), the census says {expected}"),
    )
}
