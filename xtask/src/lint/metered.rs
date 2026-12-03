//! The `metered` lint (`spec/harness.md` §3, WP-235 FR2 FU-3): the metered
//! views behind the work counters of the cost guards cannot be bypassed.
//!
//! Each listed file keeps its metered types in one private module, whose
//! fields the rest of the file cannot name. The lint holds the rest:
//! - the module is there, if the file names one of its metered lists (a file
//!   that lost it lost its meters);
//! - outside the module, the file reads none of the guarded fields (`.inner`
//!   not followed by `(`, and so on): a module made public, or a field made
//!   `pub(super)`, would let a loop read the raw record past the meter;
//! - no metered list gets a way to borrow its elements past the meter: no
//!   `impl Deref`, `DerefMut`, `Index`, `IndexMut`, `AsRef`, `AsMut`,
//!   `Borrow` or `BorrowMut` for it, and no `fn as_slice` or
//!   `fn as_mut_slice` in the file.

use super::Violation;
use super::rust_tokens::{Token, tokens};
use crate::repo::Repo;

const LINT: &str = "metered";

/// One file with metered views.
struct Metered {
    /// The file, relative to the repository root.
    path: &'static str,
    /// The private module that holds them.
    module: &'static str,
    /// The fields of its types no code outside the module may read.
    fields: &'static [&'static str],
    /// Its lists, which have no way to borrow their elements but the metered
    /// iterator.
    lists: &'static [&'static str],
}

/// The files with metered views.
const METERED: &[Metered] = &[
    Metered {
        path: "crates/slip_digest/src/units.rs",
        module: "chain_list",
        fields: &["items", "visits"],
        lists: &["ChainList"],
    },
    Metered {
        path: "crates/slip_digest/src/walk.rs",
        module: "metered",
        fields: &["buf", "visits", "inner"],
        lists: &["WorkStack", "WorkIter"],
    },
    Metered {
        path: "crates/slip_kiln/src/inclusions.rs",
        module: "metered",
        fields: &["inner", "slice", "steps"],
        lists: &["MeteredRecord"],
    },
];

/// Traits that borrow a list's elements past its meter.
const BORROWING: &[&str] =
    &["Deref", "DerefMut", "Index", "IndexMut", "AsRef", "AsMut", "Borrow", "BorrowMut"];

/// Methods that do.
const BORROWING_FNS: &[&str] = &["as_slice", "as_mut_slice"];

/// The token range of the body of `mod <name> { … }`, braces included.
fn module_range(toks: &[Token<'_>], name: &str) -> Option<(usize, usize)> {
    let at = toks
        .windows(3)
        .position(|w| w[0].text == "mod" && w[1].text == name && w[2].text == "{")?;
    let open = at + 2;
    let mut depth = 0usize;
    for (i, t) in toks.iter().enumerate().skip(open) {
        match t.text {
            "{" => depth += 1,
            "}" => {
                depth -= 1;
                if depth == 0 {
                    return Some((open, i));
                }
            }
            _ => {}
        }
    }
    Some((open, toks.len()))
}

/// The violations of one metered file's text.
fn check_text(m: &Metered, text: &str) -> Vec<(Option<usize>, String)> {
    let toks = tokens(text);
    let mut out = Vec::new();
    if !toks.iter().any(|t| m.lists.contains(&t.text)) {
        return out;
    }
    let Some((open, close)) = module_range(&toks, m.module) else {
        out.push((
            None,
            format!("has no `mod {}`, which holds its metered views (WP-235 FR2 FU-3)", m.module),
        ));
        return out;
    };
    for (i, t) in toks.iter().enumerate() {
        let next = toks.get(i + 1).map(|n| n.text);
        // `.field` not called: a field read, outside the module.
        if t.text == "."
            && !(open..=close).contains(&i)
            && let Some(f) = next.filter(|f| m.fields.contains(f))
            && toks.get(i + 2).is_none_or(|n| n.text != "(")
        {
            out.push((
                Some(t.line),
                format!(
                    "reads `.{f}` outside `mod {}`: read the record through its metered view",
                    m.module
                ),
            ));
        }
        // `fn as_slice` and its kin, anywhere in the file.
        if t.text == "fn"
            && let Some(f) = next.filter(|f| BORROWING_FNS.contains(f))
        {
            out.push((
                Some(t.line),
                format!("defines `{f}`: a metered list is read only through its metered iterator"),
            ));
        }
        // `impl … <Borrowing> … for <List>`.
        if t.text == "impl" {
            let end = toks[i..]
                .iter()
                .position(|t| t.text == "{" || t.text == ";")
                .map_or(toks.len(), |e| i + e);
            let header = &toks[i..end];
            if let Some(for_at) = header.iter().position(|t| t.text == "for")
                && let Some(list) =
                    header[for_at + 1..].iter().map(|t| t.text).find(|l| m.lists.contains(l))
                && let Some(tr) =
                    header[..for_at].iter().map(|t| t.text).find(|t| BORROWING.contains(t))
            {
                out.push((
                    Some(t.line),
                    format!("implements `{tr}` for `{list}`: a metered list is read only through its metered iterator"),
                ));
            }
        }
    }
    out
}

/// `metered`.
pub fn check(repo: &Repo) -> Vec<Violation> {
    let mut out = Vec::new();
    for m in METERED {
        if !repo.is_file(m.path) {
            continue;
        }
        let Some(text) = repo.read(m.path) else { continue };
        for (line, message) in check_text(m, &text) {
            out.push(Violation::new(m.path, line, LINT, message));
        }
    }
    out
}
