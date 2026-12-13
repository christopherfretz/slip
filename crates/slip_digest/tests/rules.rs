//! Mapped keys under rules (`spec/digest.md` §3.4, `spec/verify.md` §2.1,
//! §9.1; WP-103): one directory per case under `tests/rules/<group>/<case>/`.
//!
//! A case is a pre-image `a.cpp` (digested with no rule), a post-image
//! `b.cpp` (digested under the case's table), `rules.txt` (the table, in
//! the form `common/rules.rs` defines; absent: no rule) and `expect.txt`.
//! Any other file is a header both sides see.
//!
//! # `expect.txt`
//!
//! The lines of `spec/digest.md` §14.1 and the directive `exact derived`,
//! read as a pair test reads them, and one more form:
//!
//! - No line: the case is **equal**: the two sides' `Digests` are equal
//!   (detail `all`), as a must-equal pair's are, and no unit of either is
//!   indeterminate for a cause other than `Pending`.
//! - Otherwise the case **differs**, exactly as the lines say: over
//!   declared and `tu` units, the keys that differ are the `changed`,
//!   `added` and `removed` lines; the units of either side that are
//!   indeterminate for a cause other than `Pending` are the
//!   `indeterminate` lines (by the name the side gives them), and their
//!   keys are left out of the other lines (an indeterminate unit is
//!   unequal to everything, `spec/digest.md` §10); the `derived-*` lines
//!   are as in a `differ` pair (§14.1 rule 3).
//! - `use <n> via <v> direct <d> [kept_via <k>]`: the rule of line `<n>`
//!   of `rules.txt` counts `via(r) = v`, `direct(r) = d` and `kept_via(r)
//!   = k` (0 when the word is absent) in the post-image
//!   (`spec/verify.md` §9.1, §9.2). Not a line of §14.1: it is read here
//!   and says nothing of equality. The counts are the walk's
//!   (`Output::rule_use`, WP-069, WP-111; `tests/rule_use.rs` has the
//!   cases of §9.1 itself).
//! - `kept held <h> via <v> unfit <u> <name>` (WP-220 fix round 2): the
//!   walk's state of the `kept.txt` key `<name>` (`Output::kept`,
//!   `spec/verify.md` §9.2 "Every kept key is proved"): `<h>` entities
//!   held it, `<v>` reached it through a rule (`kept_via`), `<u>` are of a
//!   kind a `kept` line cannot name. With one such line, the walk's list
//!   is exactly the lines given (a key of `kept.txt` with no line has all
//!   three 0, so it is not in the list).
//! - `named <how> <n> <keyed|-> <name>` (WP-220 fix round 2): an entity
//!   the walk names for a count (`Output::named`, `spec/verify.md` §9.1):
//!   `<how>` `direct` or `kept_via` of the rule of line `<n>` of
//!   `rules.txt`, or `kept_unfit` of the `kept.txt` key of line `<n>`
//!   (from 1); `-` for a key with a cause; `<name>` the entity's display
//!   name. With one such line, the walk's list is exactly the lines given,
//!   and no count is left unnamed (`named_more` all 0).
//! - `collisions <n>`: the post-image's counter `digest.collisions`
//!   (`spec/digest.md` §12) is `n`. Without the line it must be 0.
//! - `refused <text>`: the table cannot be made: the resolver or
//!   `RuleTable::new` refuses it with a message that contains `<text>`
//!   (a rule `Rule::refusal` refuses, `spec/verify.md` §2.1); and the
//!   same table made without the refusal keys nothing: every unit of the
//!   post-image under it but the order unit is indeterminate. A table
//!   `RuleTable::new` itself refuses (two rules that produce one key,
//!   `spec/verify.md` §2.1, WP-111 review F1) cannot be made without the
//!   refusal: that it is not made is the check. Nothing else is checked.
//! - `made <name>`, `fixed T <name>`, `fixed M <name>` (WP-146 stage 1):
//!   the post-image's lists of ownership (`Output::made`, `Output::fixed`,
//!   `own_lists.rs`), by the name each entry gives; `lists empty` says
//!   both are empty. Optional: with no such line the lists are not
//!   checked; with one, they are exactly the lines given, in the lists'
//!   order (made, then fixed, each by its entries' order: key first), not
//!   sorted by the runner. A made entry with no post-image key (`Made::post`
//!   `None`) is `made <name> no-post`. Whatever `expect.txt` says, each
//!   list must be strictly ascending. On a mismatch, and under
//!   `SLIP_DIGEST_DUMP`, the runner prints the lists the walk gave.
//!
//! # `kept.txt` (WP-111)
//!
//! `Declared.kept` (`spec/verify.md` §2.3, §9.2): one display name per
//! line (`#` starts a comment), each the name of exactly one record of the
//! post-image under the table and the case's ownership, as `slip declare`
//! resolves a `kept` line; their keys are walked as `kept`. The walk must
//! then say every one of them is seen (`Output::kept`). Absent: `kept` is
//! empty.
//!
//! # What every case also checks
//!
//! - The post-image digested under the table twice gives the same
//!   `Output` (item 11), and digested with `rule_use` off the same
//!   `Output` but for an empty `rule_use` (`spec/verify.md` §9.5). (A table made from the lines in another order
//!   is not a second check of the walk: `RuleTable::new` sorts its rules,
//!   and under `spec/verify.md` §2.3 the order of `relocate` lines is not
//!   free.)
//! - Every record of the post-image under the table has a `Key` whose id
//!   is its `KeyId` (`records` is `Ok`: `spec/digest.md` §4.4).
//!
//! # Ownership (WP-110, `spec/verify.md` §2.1)
//!
//! - `readonly.txt`: the case's read-only files, one name per line (`#`
//!   starts a comment): a header of the case, or `main.cpp` for the main
//!   file of both sides (the runner parses `a.cpp`, `b.cpp` and `t.cpp`
//!   as `main.cpp`, so those names, the runner's own files and a name
//!   that is no file are refused). The post-image is then digested with those files
//!   read-only, as the verify job gives them (`ReadOnlyFiles` over an
//!   `Ownership` in subject paths, the case's directory as the root
//!   `/case`), and judged by `expect.txt`; and with every file owned,
//!   judged by `expect-owned.txt`, which such a case must have: the pair
//!   shows what ownership changes.
//! - A case without `readonly.txt` is digested with every file owned and
//!   judged by `expect.txt`, as before WP-110.
//! - Every case not refused: under its table with every file read-only,
//!   the post-image's digests are those under no rule (every key is the
//!   key of the empty table, rule 1 and rule 2 together).
//! - Every case, under each of its ownerships: `key_agreement` holds (a
//!   key the walk memoised for a reference is the key the entity gets
//!   alone, in a fresh walk, in another order).
//!
//! # Rebuilt files (WP-118, `spec/verify.md` §2.1)
//!
//! - `rebuilt.txt`: the case's rebuilt files, in the form of
//!   `readonly.txt` and with its refusals; a name in both files is
//!   refused. Such a case is digested (1) with its `readonly.txt` files
//!   read-only and its `rebuilt.txt` files rebuilt, judged by
//!   `expect.txt`; (2) with the `rebuilt.txt` files read-only as well,
//!   judged by `expect-undeclared.txt`; (3) with every file owned, judged
//!   by `expect-owned.txt`. Both files are required.
//! - P1: with the `rebuilt.txt` files owned and the rest as (1), the
//!   digests and the rule use equal (1)'s, unless the case has
//!   `expect-as-owned.txt`, which then judges that ownership (an entity
//!   with C language linkage declared in a rebuilt file, R2.2).
//! - `relied <file>…` (the entries relied on, in `rebuilt.txt`'s sorted
//!   order, one line) and `declares <file> rule <n> mapped <m> left <l>
//!   [left_kept <k>]` (`<n>` the rule's line in `rules.txt`, as in `use`)
//!   are lines of `expect.txt`, checked in every case that has
//!   `rebuilt.txt` against the walk's `Output::rebuilt`: no line means
//!   none, and a line the walk does not give, or a row with no line, fails
//!   the case. The other files of such a case, and every case without
//!   `rebuilt.txt`, give none.
//! - P2: every case that has `readonly.txt` and no `rebuilt.txt` is
//!   digested once more with its `readonly.txt` files rebuilt: the
//!   digests and the rule use equal the run with every file owned, unless
//!   the case has `rebuilt-differs.txt`, whose first line is the reason
//!   (it must name C language linkage) and whose other lines judge that
//!   run in `expect.txt`'s form.

mod common;
#[path = "../../../tests/common/scratch.rs"]
mod scratch;

use std::collections::BTreeSet;
use std::path::Path;

use common::rules::{Line, Table, read, table};
use common::{Digested, Expect, Side};
use slip_digest::records::{Record, records};
use slip_digest::{Cause, Detail, Input, Options, Output, ReadOnly, ReadOnlyFiles, RebuiltOutput};
use slip_model::agreement::How;
use slip_model::digests::GroupClass;
use slip_model::keys::RuleTable;
use slip_model::transform::Ownership;

/// Which files of a case's post-image are read-only.
#[derive(Clone, Debug)]
enum Own {
    /// Every file owned (WP-103's behaviour).
    All,
    /// The files of `readonly.txt`.
    Listed(Vec<String>),
    /// WP-118: the files of `readonly` read-only, those of `rebuilt`
    /// rebuilt, the rest owned.
    Rebuilt { readonly: Vec<String>, rebuilt: Vec<String> },
}

/// The files of a case that are the runner's, not the parse's sources.
const CONTROL: &[&str] = &[
    "expect.txt",
    "expect-owned.txt",
    "rules.txt",
    "readonly.txt",
    "relocate.txt",
    "kept.txt",
    "existing.txt",
    "enumerate.txt",
    "rebuilt.txt",
    "expect-undeclared.txt",
    "expect-as-owned.txt",
    "rebuilt-differs.txt",
];

/// `readonly.txt` (absent: `None`): each line a header of the case or
/// `main.cpp` (the main file of both sides).
fn readonly_of(dir: &Path) -> Result<Option<Vec<String>>, String> {
    listed_of(dir, "readonly.txt")
}

/// `rebuilt.txt` (absent: `None`), in the form of `readonly.txt` (WP-118).
fn rebuilt_of(dir: &Path) -> Result<Option<Vec<String>>, String> {
    listed_of(dir, "rebuilt.txt")
}

/// A list of the case's files, `file` (absent: `None`): each line a
/// header of the case or `main.cpp` (the main file of both sides).
fn listed_of(dir: &Path, file: &str) -> Result<Option<Vec<String>>, String> {
    let Ok(text) = std::fs::read_to_string(dir.join(file)) else {
        return Ok(None);
    };
    let mut out = Vec::new();
    for (n, l) in text.lines().enumerate() {
        let l = l.split('#').next().unwrap_or("").trim();
        if l.is_empty() {
            continue;
        }
        // The runner parses each side's main file (`a.cpp`, `b.cpp`, or
        // `t.cpp`) as `main.cpp`: that is the name that makes it
        // read-only. A line that names no file the parse has is refused:
        // it would have no effect.
        if matches!(l, "a.cpp" | "b.cpp" | "t.cpp") {
            return Err(format!(
                "{file}:{}: `{l}` is parsed as `main.cpp`; name `main.cpp` for the main \
                 file of both sides",
                n + 1
            ));
        }
        if CONTROL.contains(&l) || (l != "main.cpp" && !dir.join(l).is_file()) {
            return Err(format!("{file}:{}: `{l}` is no file the case parses", n + 1));
        }
        out.push(l.to_owned());
    }
    if out.is_empty() {
        return Err(format!("{file} names no file"));
    }
    out.sort();
    out.dedup();
    Ok(Some(out))
}

/// The case's subject root.
const ROOT: &str = "/case";

/// The read-only files of `input` as the verify job decides them
/// (`ReadOnlyFiles::new`): an `Ownership` in subject paths, the case's
/// files under [`ROOT`], the listed ones read-only; a buffer that is no
/// file has the empty path.
fn listed_files(input: &Input<'_>, listed: &[String], rebuilt: &[String]) -> ReadOnlyFiles {
    let paths = |l: &[String]| {
        let mut v: Vec<Vec<u8>> = l.iter().map(|n| format!("{ROOT}/{n}").into_bytes()).collect();
        v.sort();
        v
    };
    let (readonly, rebuilt) = (paths(listed), paths(rebuilt));
    let o = Ownership { owned: vec![ROOT.as_bytes().to_vec()], readonly, rebuilt };
    let subject = |f| {
        let p = (input.subject_path)(f);
        if p.is_empty() { p } else { [format!("{ROOT}/").as_bytes(), &p].concat() }
    };
    ReadOnlyFiles::new(Some(&o), input.sm, &subject)
}

/// Runs `f` with the `ReadOnly` of `own` over `input`.
fn with_own<R>(input: &Input<'_>, own: &Own, f: impl FnOnce(ReadOnly<'_>) -> R) -> R {
    match own {
        Own::All => f(ReadOnly::NO_FILE),
        Own::Listed(l) => {
            let files = listed_files(input, l, &[]);
            f(ReadOnly::files(&files))
        }
        Own::Rebuilt { readonly, rebuilt } => {
            let files = listed_files(input, readonly, rebuilt);
            f(ReadOnly::files(&files))
        }
    }
}

/// The rebuilt files of `own`, sorted (the order of `Ownership.rebuilt`).
fn rebuilt_names(own: &Own) -> &[String] {
    match own {
        Own::Rebuilt { rebuilt, .. } => rebuilt,
        Own::All | Own::Listed(_) => &[],
    }
}

/// The `relied` and `declares` lines of `r` (WP-118), as `expect.txt`
/// writes them: the entries by their names in `own`'s rebuilt list, the
/// files by their names in the case, the rules by their lines in
/// `rules.txt`.
fn rebuilt_lines(t: &Table, own: &Own, r: &RebuiltOutput) -> Result<BTreeSet<String>, String> {
    let names = rebuilt_names(own);
    let mut out = BTreeSet::new();
    if !r.relied.is_empty() {
        let mut words = Vec::new();
        for &i in &r.relied {
            let n = names.get(i as usize).ok_or_else(|| format!("relied: no entry {i}"))?;
            words.push(n.clone());
        }
        out.insert(format!("relied {}", words.join(" ")));
    }
    if !r.declares.windows(2).all(|w| (&w[0].file, w[0].rule) < (&w[1].file, w[1].rule)) {
        return Err(format!("declares is not strictly ascending: {:?}", r.declares));
    }
    for d in &r.declares {
        if d.mapped == 0 && d.left == 0 && d.left_kept == 0 {
            return Err(format!("a declares row counts nothing: {d:?}"));
        }
        let file = String::from_utf8_lossy(&d.file).into_owned();
        let rule =
            t.table.rules().get(d.rule).ok_or_else(|| format!("declares: no rule {}", d.rule))?;
        let line = t
            .rules
            .iter()
            .find(|(_, x)| x == rule)
            .map(|(l, _)| *l)
            .ok_or_else(|| format!("declares: rule {} is on no line", d.rule))?;
        let kept =
            if d.left_kept > 0 { format!(" left_kept {}", d.left_kept) } else { String::new() };
        out.insert(format!(
            "declares {file} rule {line} mapped {} left {}{kept}",
            d.mapped, d.left
        ));
    }
    Ok(out)
}

/// What a case's `expect.txt` says.
struct Expected {
    lines: BTreeSet<Expect>,
    exact: bool,
    /// `use` lines: the rule's line, `via`, `direct`, `kept_via`.
    uses: Vec<Count>,
    /// `collisions <n>` (absent: 0).
    collisions: u64,
    /// `refused <text>`.
    refused: Option<String>,
    /// The `made` and `fixed` lines, in their order; `lists empty` is an
    /// empty list; `None` when there is no such line.
    lists: Option<Vec<String>>,
    /// The `relied` and `declares` lines (WP-118), their words joined by
    /// one space.
    rebuilt: BTreeSet<String>,
    /// `alternate <written> => <alt>` lines (WP-143): every alternate step 1a
    /// takes against the pre-image.
    alternates: BTreeSet<String>,
    /// `opening <namespace>` lines (WP-143 F3): expected missing owned-opening notes.
    openings: BTreeSet<String>,
    /// `surplus <rule_line> <count>` lines (WP-143 Item 5), optional.
    surplus: Vec<(usize, u64)>,
    /// `kept held <h> via <v> unfit <u> <name>` lines (WP-220 fix round
    /// 2), normalised as [`Post::kept`] writes them; `None` with no line.
    kept: Option<BTreeSet<String>>,
    /// `named <how> <n> <keyed|-> <name>` lines (WP-220 fix round 2), as
    /// [`Post::named`] writes them; `None` with no line.
    named: Option<BTreeSet<String>>,
}

fn expected(dir: &Path, file: &str) -> Result<Expected, String> {
    let text = std::fs::read_to_string(dir.join(file)).unwrap_or_default();
    expected_text(&text, file)
}

fn parse_wp143_line(
    l: &str,
    file: &str,
    n: usize,
    alternates: &mut BTreeSet<String>,
    openings: &mut BTreeSet<String>,
    surplus: &mut Vec<(usize, u64)>,
) -> Result<bool, String> {
    if let Some(rest) = l.strip_prefix("alternate ") {
        if !rest.contains(" => ") {
            return Err(format!("{file}:{n}: `{l}` is not `alternate <written> => <alt>`"));
        }
        alternates.insert(rest.trim().to_owned());
        return Ok(true);
    }
    if let Some(ns) = l.strip_prefix("opening ") {
        openings.insert(ns.trim().to_owned());
        return Ok(true);
    }
    if let Some(rest) = l.strip_prefix("surplus ") {
        let w: Vec<&str> = rest.split_whitespace().collect();
        let parsed = match w.as_slice() {
            [line, count] => line.parse::<usize>().ok().zip(count.parse::<u64>().ok()),
            _ => None,
        };
        surplus
            .push(parsed.ok_or_else(|| {
                format!("{file}:{n}: `{l}` is not `surplus <rule_line> <count>`")
            })?);
        return Ok(true);
    }
    Ok(false)
}

fn parse_rebuilt_line(
    l: &str,
    file: &str,
    n: usize,
    rebuilt: &mut BTreeSet<String>,
) -> Result<bool, String> {
    if !l.starts_with("relied ") && !l.starts_with("declares ") {
        return Ok(false);
    }
    let w: Vec<&str> = l.split_whitespace().collect();
    let ok = match w.as_slice() {
        ["relied", _, ..] => true,
        ["declares", _, "rule", rule, "mapped", mapped, "left", left, rest @ ..] => {
            [rule, mapped, left].iter().all(|v| v.parse::<u64>().is_ok())
                && match rest {
                    [] => true,
                    ["left_kept", kept] => kept.parse::<u64>().is_ok_and(|k| k > 0),
                    _ => false,
                }
        }
        _ => false,
    };
    if !ok {
        return Err(format!(
            "{file}:{n}: `{l}` is not `relied <file>…` or `declares <file> rule <n> \
             mapped <n> left <n> [left_kept <n>]`"
        ));
    }
    if !rebuilt.insert(w.join(" ")) {
        return Err(format!("{file}:{n}: `{l}` is given twice"));
    }
    Ok(true)
}

#[allow(clippy::too_many_lines, reason = "one arm per directive of the head of this file")]
fn expected_text(text: &str, file: &str) -> Result<Expected, String> {
    let (lines, exact, own) = common::expect_text(text, |l| {
        l.starts_with("use ")
            || l.starts_with("collisions ")
            || l.starts_with("refused ")
            || l.starts_with("made ")
            || l.starts_with("fixed ")
            || l == "lists empty"
            || l.starts_with("relied ")
            || l.starts_with("declares ")
            || l.starts_with("alternate ")
            || l.starts_with("opening ")
            || l.starts_with("surplus ")
            || l.starts_with("kept ")
            || l.starts_with("named ")
    })?;
    let mut rebuilt = BTreeSet::new();
    let mut alternates = BTreeSet::new();
    let mut openings = BTreeSet::new();
    let mut surplus = Vec::new();
    let mut uses = Vec::new();
    let (mut collisions, mut refused) = (0, None);
    let mut lists: Option<Vec<String>> = None;
    let mut kept: Option<BTreeSet<String>> = None;
    let mut named: Option<BTreeSet<String>> = None;
    for (n, l) in own {
        if let Some(rest) = l.strip_prefix("named ") {
            let Some(line) = named_line(rest) else {
                return Err(format!("{file}:{n}: `{l}` is not `named <how> <n> <keyed|-> <name>`"));
            };
            named.get_or_insert_with(BTreeSet::new).insert(line);
            continue;
        }
        if let Some(rest) = l.strip_prefix("kept ") {
            let w: Vec<&str> = rest.split_whitespace().collect();
            let ok = match w.as_slice() {
                ["held", h, "via", v, "unfit", u, _, ..] => {
                    [h, v, u].iter().all(|x| x.parse::<u64>().is_ok())
                }
                _ => false,
            };
            if !ok {
                return Err(format!(
                    "{file}:{n}: `{l}` is not `kept held <n> via <n> unfit <n> <name>`"
                ));
            }
            if !kept.get_or_insert_with(BTreeSet::new).insert(w.join(" ")) {
                return Err(format!("{file}:{n}: `{l}` is given twice"));
            }
            continue;
        }
        if parse_wp143_line(&l, file, n, &mut alternates, &mut openings, &mut surplus)? {
            continue;
        }
        if l == "lists empty" {
            lists.get_or_insert_with(Vec::new);
            continue;
        }
        if parse_rebuilt_line(&l, file, n, &mut rebuilt)? {
            continue;
        }
        if l.starts_with("made ") || l.starts_with("fixed ") {
            let ok =
                l.starts_with("made ") || l.starts_with("fixed T ") || l.starts_with("fixed M ");
            if !ok {
                return Err(format!(
                    "{file}:{n}: `{l}` is not `fixed T <name>` or `fixed M <name>`"
                ));
            }
            lists.get_or_insert_with(Vec::new).push(l.trim().to_owned());
            continue;
        }
        if let Some(c) = l.strip_prefix("collisions ") {
            collisions = c
                .trim()
                .parse()
                .map_err(|_| format!("expect.txt:{n}: `{l}` is not `collisions <n>`"))?;
            continue;
        }
        if let Some(t) = l.strip_prefix("refused ") {
            refused = Some(t.trim().to_owned());
            continue;
        }
        let w: Vec<&str> = l.split_whitespace().collect();
        let parsed =
            match w.as_slice() {
                ["use", line, "via", v, "direct", d, rest @ ..] => {
                    let k = match rest {
                        [] => Some(0),
                        ["kept_via", k] => k.parse().ok(),
                        _ => None,
                    };
                    line.parse().ok().zip(v.parse().ok()).zip(d.parse().ok()).zip(k).map(
                        |(((line, via), direct), kept_via)| Count { line, via, direct, kept_via },
                    )
                }
                _ => None,
            };
        uses.push(parsed.ok_or_else(|| {
            format!("expect.txt:{n}: `{l}` is not `use <line> via <n> direct <n> [kept_via <n>]`")
        })?);
    }
    Ok(Expected {
        lines,
        exact,
        uses,
        collisions,
        refused,
        lists,
        rebuilt,
        alternates,
        openings,
        surplus,
        kept,
        named,
    })
}

/// The lines of `rules.txt` (absent: none).
fn lines_of(dir: &Path) -> Result<Vec<(usize, Line)>, String> {
    match std::fs::read_to_string(dir.join("rules.txt")) {
        Ok(text) => read(&text),
        Err(_) => Ok(Vec::new()),
    }
}

/// One `use` line: the rule's line in `rules.txt` and its three counts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Count {
    line: usize,
    via: u64,
    direct: u64,
    kept_via: u64,
}

/// `kept.txt` (absent: none): the display names, in order.
fn kept_names(dir: &Path) -> Vec<String> {
    let text = std::fs::read_to_string(dir.join("kept.txt")).unwrap_or_default();
    text.lines()
        .map(|l| l.split('#').next().unwrap_or("").trim())
        .filter(|l| !l.is_empty())
        .map(str::to_owned)
        .collect()
}

/// The keys of `names` among `recs`, ascending: each the name of exactly
/// one record.
fn kept_keys(names: &[String], recs: &[Record]) -> Result<Vec<slip_model::Digest>, String> {
    let mut out = Vec::new();
    for n in names {
        let ids: BTreeSet<_> = recs.iter().filter(|r| &r.name == n).map(|r| r.id).collect();
        match ids.len() {
            1 => out.extend(ids),
            0 => return Err(format!("kept.txt: `{n}` names no record of the post-image")),
            _ => return Err(format!("kept.txt: `{n}` names {} keys", ids.len())),
        }
    }
    out.sort();
    out.dedup();
    Ok(out)
}

/// `existing.txt` (WP-144, absent: both empty): one entry per line (`#`
/// starts a comment). `<name>` resolves in the pre-image's records (`pre`);
/// `post <name>` resolves in the post-image's unruled records (`plain`,
/// for cases like `moved-listed-by-mistake` or `collision-observer-moved`
/// where the listed key is not declared in this observer's pre-image).
/// `<name> @ <file>` (or `post <name> @ <file>`) produces an
/// `ExistingLocal` entry for `<file>`.
fn existing_of(
    dir: &Path,
    pre: &[Record],
    plain: &[Record],
) -> Result<(Vec<slip_model::Digest>, Vec<slip_model::declared::ExistingLocal>), String> {
    let Ok(text) = std::fs::read_to_string(dir.join("existing.txt")) else {
        return Ok((Vec::new(), Vec::new()));
    };
    let resolve_key =
        |src: &[Record], which: &str, name: &str| -> Result<slip_model::Digest, String> {
            let ids: BTreeSet<_> = src.iter().filter(|r| r.name == name).map(|r| r.id).collect();
            match ids.len() {
                1 => Ok(*ids.iter().next().unwrap()),
                0 => Err(format!("existing.txt: `{name}` names no record of {which}")),
                _ => Err(format!("existing.txt: `{name}` names {} keys in {which}", ids.len())),
            }
        };
    let mut existing = Vec::new();
    let mut local = Vec::new();
    for line in text.lines() {
        let l = line.split('#').next().unwrap_or("").trim();
        if l.is_empty() {
            continue;
        }
        let (src, which, rest) = match l.strip_prefix("post ") {
            Some(r) => (plain, "the unruled post-image", r.trim()),
            None => (pre, "the pre-image", l),
        };
        if let Some((name, file)) = rest.split_once(" @ ") {
            let key = resolve_key(src, which, name.trim())?;
            local.push(slip_model::declared::ExistingLocal {
                key,
                file: file.trim().as_bytes().to_vec(),
            });
        } else {
            existing.push(resolve_key(src, which, rest)?);
        }
    }
    existing.sort();
    existing.dedup();
    local.sort();
    local.dedup();
    Ok((existing, local))
}

fn digest_under(
    input: &Input<'_>,
    rules: &RuleTable,
    read_only: ReadOnly<'_>,
    existing: &[slip_model::Digest],
    existing_local: &[slip_model::declared::ExistingLocal],
) -> Output {
    digest_with(input, rules, read_only, existing, existing_local, false, &[])
}

fn digest_with(
    input: &Input<'_>,
    rules: &RuleTable,
    read_only: ReadOnly<'_>,
    existing: &[slip_model::Digest],
    existing_local: &[slip_model::declared::ExistingLocal],
    rule_use: bool,
    kept: &[slip_model::Digest],
) -> Output {
    slip_digest::digest_kept(
        input,
        &Options {
            rules,
            read_only,
            existing,
            existing_local,
            existing_openings: &[],
            detail: Detail::All,
            names: true,
            rule_use,
            reach_net: false,
            owned_lists: false,
        },
        kept,
    )
}

/// What the post-image gives, from one parse.
struct Post {
    table: Table,
    digested: Digested,
    /// The counts of each `use` line's rule.
    uses: Vec<Count>,
    /// The post-image under no rule, when the table is not empty.
    unruled: Option<Output>,
    /// The walk's `relied` and `declares` lines (WP-118).
    rebuilt: BTreeSet<String>,
    /// The walk's kept keys (`Output::kept`), each as
    /// `held <h> via <v> unfit <u> <name>`, `<name>` its `kept.txt` line.
    kept: BTreeSet<String>,
    /// The walk's named entities (`Output::named`), as `named` lines
    /// write them, and its `named_more`.
    named: (BTreeSet<String>, [u64; 3]),
}

/// The counts of the rule of line `n` in the walk's `rule_use` (0 for a
/// rule with no `Use`).
fn rule_use(out: &Output, t: &Table, n: usize) -> Result<Count, String> {
    let Some((_, rule)) = t.rules.iter().find(|(l, _)| *l == n) else {
        return Err(format!("`use {n}`: no rule on line {n} of rules.txt"));
    };
    let index = t.table.rules().iter().position(|r| r == rule).map(|i| i as u64);
    let u = out.rule_use.iter().find(|u| Some(u.rule) == index);
    Ok(Count {
        line: n,
        via: u.map_or(0, |u| u.via),
        direct: u.map_or(0, |u| u.direct),
        kept_via: u.map_or(0, |u| u.kept_via),
    })
}

/// The table of a case whose `expect.txt` says `refused <text>`: it must
/// be refused, with `<text>` in the message. And the same table made
/// without the refusal (as a container may hold it, `Rule::refusal`)
/// must key nothing: every unit of the post-image under it but the
/// order unit is indeterminate, under the table as a `Declared` container
/// writes and reads it.
fn refused_side(dir: &Path, pre: &[Record], text: &str) -> Result<(), String> {
    let lines = lines_of(dir)?;
    common::with_side(dir, Side::B, |input| -> Result<(), String> {
        let plain = records(input, &RuleTable::empty(), ReadOnly::EVERY_FILE, &[], &[], &[])?;
        match table(&lines, pre, &plain) {
            Ok(t) => return Err(format!("the table is not refused: {:#?}", t.table.rules())),
            Err(e) if e.contains(text) => {}
            Err(e) => return Err(format!("refused, but not with `{text}`: {e}")),
        }
        let kept = match common::rules::table_with(&lines, pre, &plain, false) {
            Ok(t) => t,
            // No door makes it (`RuleTable::new`, and `from_sorted` behind a
            // container: `crates/slip_model/tests/keys.rs`).
            Err(e) if e.contains("not a table") => return Ok(()),
            Err(e) => return Err(e),
        };
        if kept.table.refused().is_none() {
            return Err("the table made without the refusal holds no refused rule".into());
        }
        // Through the container end to end, as `slip verify` reads it: a
        // `Declared` holding the table (and, as it must, the run's files),
        // written and read back.
        let declared = slip_model::declared::Declared::new(
            kept.table.rules().to_vec(),
            vec![],
            vec![],
            vec![],
        )
        .map_err(|e| format!("the container refuses the table: {e}"))?
        .with_files(Some(Ownership {
            owned: vec![ROOT.as_bytes().to_vec()],
            readonly: vec![],
            rebuilt: Vec::new(),
        }));
        let read = slip_model::declared::Declared::from_bytes(&declared.to_bytes())
            .map_err(|e| format!("the container cannot be read: {e}"))?;
        if read.rules().refused().is_none() {
            return Err("the table read from the container holds no refused rule".into());
        }
        let d = common::digested(digest_under(input, read.rules(), ReadOnly::NO_FILE, &[], &[]));
        let keyed: Vec<&str> = d
            .units
            .values()
            .flatten()
            .filter(|u| u.flags & 1 == 0 && u.name != "<order>")
            .map(|u| u.name.as_str())
            .collect();
        if !keyed.is_empty() {
            return Err(format!("units keyed under a refused table: {keyed:?}"));
        }
        Ok(())
    })?
}

/// The walk's named entities (`Output::named`) as `named` lines write
/// them: the line of `rules.txt` of the rule, or of `kept.txt` for
/// `kept_unfit`.
fn named_lines(
    t: &Table,
    rows: &[slip_model::agreement::Named],
) -> Result<BTreeSet<String>, String> {
    let mut named = BTreeSet::new();
    for x in rows {
        let line = match x.how {
            How::KeptUnfit => x.rule + 1,
            How::Direct | How::KeptVia => {
                let rule = &t.table.rules()[usize::try_from(x.rule).unwrap()];
                let Some((l, _)) = t.rules.iter().find(|(_, r)| r == rule) else {
                    return Err(format!("named: rule {} has no line", x.rule));
                };
                *l as u64
            }
        };
        let keyed = if x.keyed { "keyed" } else { "-" };
        named.insert(format!("{} {line} {keyed} {}", x.how.word(), x.name));
    }
    Ok(named)
}

/// A `named <how> <n> <keyed|-> <name>` line's words after `named`, or
/// `None` when it is not one.
fn named_line(rest: &str) -> Option<String> {
    let w: Vec<&str> = rest.split_whitespace().collect();
    match w.as_slice() {
        [how, line, keyed, _, ..]
            if ["direct", "kept_via", "kept_unfit"].contains(how)
                && line.parse::<u64>().is_ok()
                && ["keyed", "-"].contains(keyed) =>
        {
            Some(w.join(" "))
        }
        _ => None,
    }
}

/// The post-image under the case's table with the files of `own`
/// read-only; and, once per case (`properties`), the two properties of
/// the head of this file.
#[allow(clippy::too_many_lines, reason = "the walks of one side, and their checks, in order")]
fn post_side(
    dir: &Path,
    pre: &[Record],
    uses: &[Count],
    own: &Own,
    properties: bool,
) -> Result<Post, String> {
    let lines = lines_of(dir)?;
    common::with_side(dir, Side::B, |input| -> Result<Post, String> {
        let plain = records(input, &RuleTable::empty(), ReadOnly::EVERY_FILE, &[], &[], &[])?;
        let t = table(&lines, pre, &plain)?;
        let (existing, existing_local) = existing_of(dir, pre, &plain)?;
        with_own(input, own, move |ro| -> Result<Post, String> {
            let recs = records(input, &t.table, ro, &existing, &existing_local, &[])
                .map_err(|e| format!("records under the table: {e}"))?;
            let names = kept_names(dir);
            let kept = kept_keys(&names, &recs)?;
            let first = digest_with(input, &t.table, ro, &existing, &existing_local, true, &kept);
            if digest_with(input, &t.table, ro, &existing, &existing_local, true, &kept) != first {
                return Err("the post-image under its table: two walks differ".into());
            }
            if first.kept.iter().map(|k| k.index).collect::<Vec<_>>()
                != (0..kept.len() as u64).collect::<Vec<_>>()
            {
                return Err(format!("kept: {} keys, the walk saw {:?}", kept.len(), first.kept));
            }
            if std::env::var_os("SLIP_DIGEST_DUMP").is_some() {
                // WP-146's inertness check: every field the walk gave
                // before its lists, in full (not the lists themselves).
                let o = &first;
                eprintln!("=== {} post {own:?}", common::rel(dir));
                eprintln!("  digests {:?}", o.digests);
                eprintln!("  counters {:?}", o.counters);
                eprintln!("  causes {:?}", o.causes);
                eprintln!("  names {:?}", o.names);
                eprintln!("  rule_use {:?}", o.rule_use);
                eprintln!("  kept {:?}", o.kept);
                eprintln!("  name_strings {:?}", o.name_strings);
            }
            let off = digest_under(input, &t.table, ro, &existing, &existing_local);
            let cleared = Output {
                rule_use: Vec::new(),
                kept: Vec::new(),
                named: Vec::new(),
                named_more: [0; 3],
                made: Vec::new(),
                fixed: Vec::new(),
                rebuilt: RebuiltOutput::default(),
                namespace_surplus: Vec::new(),
                existing_use: slip_model::ExistingUse::default(),
                ..first.clone()
            };
            if !off.rule_use.is_empty()
                || !off.kept.is_empty()
                || !off.made.is_empty()
                || !off.fixed.is_empty()
                || off.rebuilt != RebuiltOutput::default()
                || !off.namespace_surplus.is_empty()
                || !off.existing_use.is_empty()
                || cleared != off
            {
                return Err("the post-image under its table: rule_use on and off differ".into());
            }
            slip_digest::records::key_agreement(
                input,
                &t.table,
                ro,
                &existing,
                &existing_local,
                &[],
            )
            .map_err(|e| format!("key agreement ({own:?}): {e}"))?;
            let mut got = Vec::new();
            for c in uses {
                got.push(rule_use(&first, &t, c.line)?);
            }
            let unruled = (!t.table.is_empty())
                .then(|| digest_under(input, &RuleTable::empty(), ReadOnly::EVERY_FILE, &[], &[]));
            if properties && let Some(u) = &unruled {
                // Every file read-only: every key is the empty table's.
                let none =
                    digest_under(input, &t.table, ReadOnly::EVERY_FILE, &existing, &existing_local);
                if none.digests != u.digests || none.causes != u.causes {
                    return Err(
                        "every file read-only: the digests are not those under no rule".into()
                    );
                }
                slip_digest::records::key_agreement(
                    input,
                    &t.table,
                    ReadOnly::EVERY_FILE,
                    &existing,
                    &existing_local,
                    &[],
                )
                .map_err(|e| format!("key agreement (every file read-only): {e}"))?;
            }
            let rebuilt = rebuilt_lines(&t, own, &first.rebuilt)?;
            let mut kept_lines = BTreeSet::new();
            for k in &first.kept {
                let key = kept[usize::try_from(k.index).unwrap()];
                for n in &names {
                    if kept_keys(std::slice::from_ref(n), &recs)? == [key] {
                        kept_lines
                            .insert(format!("held {} via {} unfit {} {n}", k.held, k.via, k.unfit));
                    }
                }
            }
            let entities = named_lines(&t, &first.named)?;
            let named_more = first.named_more;
            Ok(Post {
                table: t,
                digested: common::digested(first),
                uses: got,
                unruled,
                rebuilt,
                kept: kept_lines,
                named: (entities, named_more),
            })
        })
    })?
}

/// The names of the units of `d` indeterminate for a cause other than
/// `Pending`, and their keys. A key of several units (a collision) has
/// every name the side gives its units.
fn hard(d: &Digested) -> (BTreeSet<String>, BTreeSet<slip_model::Digest>) {
    let (mut names, mut keys) = (BTreeSet::new(), BTreeSet::new());
    for (k, v) in &d.units {
        if v.iter().any(|u| u.flags & 1 != 0 && !matches!(u.cause, Some(Cause::Pending(_)) | None))
        {
            keys.insert(*k);
            names.extend(d.output.names.iter().filter(|(x, _)| x == k).map(|(_, n)| n.clone()));
        }
    }
    (names, keys)
}

fn declared(d: &Digested, key: &slip_model::Digest) -> Vec<(GroupClass, slip_model::Digest, u64)> {
    d.units
        .get(key)
        .into_iter()
        .flatten()
        .filter(|u| u.class != GroupClass::Derived)
        .map(|u| (u.class, u.digest, u.flags))
        .collect()
}

/// Declared and `tu` units of `b` after step 1a (`spec/verify.md` §4,
/// WP-143) against `a`, grouped by key: `(class, digest, flags)` sorted.
/// Delegates directly to `slip_verify::apply_step1a` (single implementation).
fn declared_after_step1a(
    a: &Digested,
    b: &Digested,
) -> std::collections::BTreeMap<slip_model::Digest, Vec<(GroupClass, slip_model::Digest, u64)>> {
    let alts = b.output.digests.alt.as_ref().map_or(&[][..], |x| x.alternates.as_slice());
    let mut out: std::collections::BTreeMap<
        slip_model::Digest,
        Vec<(GroupClass, slip_model::Digest, u64)>,
    > = std::collections::BTreeMap::new();
    for g in &b.output.digests.groups {
        if g.class == GroupClass::Derived {
            continue;
        }
        let q_units = g.units.as_deref().unwrap_or(&[]);
        let p_units = a
            .output
            .digests
            .groups
            .binary_search_by(|pg| (pg.class, pg.file.as_slice()).cmp(&(g.class, &g.file)))
            .ok()
            .and_then(|i| a.output.digests.groups[i].units.as_deref())
            .unwrap_or(&[]);
        let lo = alts.partition_point(|x| (x.class, x.file.as_slice()) < (g.class, &g.file));
        let hi =
            lo + alts[lo..].partition_point(|x| (x.class, x.file.as_slice()) == (g.class, &g.file));
        let after = slip_verify::apply_step1a(p_units, q_units, &alts[lo..hi]);
        for u in after {
            out.entry(u.key).or_default().push((g.class, u.digest, u.flags));
        }
    }
    for v in out.values_mut() {
        v.sort_unstable();
    }
    out
}

/// Checks `slip_verify::at_sums` and `compare_groups_with_alternates` agree
/// over `G` and over all groups on `(a, b)` (WP-143 exactness on real C++).
fn check_verify_exactness(a: &Digested, b: &Digested) -> Result<(), String> {
    let pre = &a.output.digests;
    let post = &b.output.digests;
    slip_verify::comparable(pre, post).map_err(|e| format!("comparable: {e}"))?;
    let pre_all: Vec<&_> = pre.groups.iter().collect();
    let post_all: Vec<&_> = post.groups.iter().collect();
    let alts = post.alt.as_ref().map_or(&[][..], |x| x.alternates.as_slice());
    let ex = slip_verify::Exemptions::none();
    let full = slip_verify::compare_groups_with_alternates(&pre_all, &post_all, alts, &ex)
        .map_err(|e| format!("compare_groups_with_alternates(all): {e}"))?;
    match slip_verify::at_sums(pre, post) {
        slip_verify::AtSums::Equal => {
            if !full.findings.is_empty() || full.only_pre != 0 || full.only_post != 0 {
                return Err(format!(
                    "at_sums returned Equal, but full comparison gave findings={:?}, only_pre={}, only_post={}",
                    full.findings, full.only_pre, full.only_post
                ));
            }
        }
        slip_verify::AtSums::Differing(g) => {
            if g.is_empty() {
                return Err("at_sums returned empty Differing(G)".into());
            }
            let in_g = |grp: &&slip_model::digests::Group| {
                g.binary_search_by(|(c, f)| (*c, f.as_slice()).cmp(&(grp.class, &grp.file))).is_ok()
            };
            let pre_g: Vec<&_> = pre.groups.iter().filter(in_g).collect();
            let post_g: Vec<&_> = post.groups.iter().filter(in_g).collect();
            let restricted =
                slip_verify::compare_groups_with_alternates(&pre_g, &post_g, alts, &ex)
                    .map_err(|e| format!("compare_groups_with_alternates(G): {e}"))?;
            if restricted != full {
                return Err(format!(
                    "at_sums restriction to G disagreed with full comparison:\n  restricted={restricted:?}\n  full={full:?}"
                ));
            }
        }
    }
    Ok(())
}

fn judge_equal_case(
    e: &Expected,
    a: &Digested,
    b: &Digested,
    alt_problems: Vec<String>,
) -> Result<(), String> {
    if e.exact {
        return Err("`exact derived` in an equal case".into());
    }
    let (ia, _) = hard(a);
    let (ib, _) = hard(b);
    let mut problems: Vec<String> =
        ia.iter().map(|n| format!("side A: indeterminate {n}")).collect();
    problems.extend(ib.iter().map(|n| format!("side B: indeterminate {n}")));
    problems.extend(alt_problems);
    if b.output.digests.alt.is_none() {
        if let Err(p) = common::pairs::judge_equal(a, b) {
            problems.push(p);
        }
    } else {
        let pre_all: Vec<&_> = a.output.digests.groups.iter().collect();
        let post_all: Vec<&_> = b.output.digests.groups.iter().collect();
        let alts = b.output.digests.alt.as_ref().map_or(&[][..], |x| x.alternates.as_slice());
        let cmp = slip_verify::compare_groups_with_alternates(
            &pre_all,
            &post_all,
            alts,
            &slip_verify::Exemptions::none(),
        )
        .map_err(|err| format!("compare_groups_with_alternates: {err}"))?;
        if !cmp.findings.is_empty() || cmp.only_pre != 0 || cmp.only_post != 0 {
            let names: Vec<String> = cmp
                .findings
                .iter()
                .map(|f| {
                    let nm = f.key.map_or_else(
                        || "-".to_owned(),
                        |k| if a.units.contains_key(&k) { a.name(&k) } else { b.name(&k) },
                    );
                    format!("{:?} {nm}", f.kind)
                })
                .collect();
            problems.push(format!(
                "expected equal after step 1a, got findings={names:?}, only_pre={}, only_post={}",
                cmp.only_pre, cmp.only_post
            ));
        }
    }
    problems.extend(common::pairs::judge_names(&e.lines, a, b, true));
    if problems.is_empty() { Ok(()) } else { Err(problems.join("\n")) }
}

/// The judgment of a case (the head of this file).
fn judge(e: &Expected, a: &Digested, b: &Digested) -> Result<(), String> {
    check_verify_exactness(a, b)?;
    let taken: BTreeSet<String> =
        slip_verify::taken_alternates(&a.output.digests, &b.output.digests)
            .into_iter()
            .map(|t| format!("{} => {}", b.name(&t.written_key), a.name(&t.alt_key)))
            .collect();
    let mut alt_problems = Vec::new();
    if taken != e.alternates {
        let missing: Vec<_> = e.alternates.difference(&taken).collect();
        let extra: Vec<_> = taken.difference(&e.alternates).collect();
        alt_problems.push(format!(
            "alternates taken: expected but not taken: {missing:?}; taken but not expected: {extra:?}"
        ));
    }
    let lines = common::pairs::without_names(&e.lines);
    if lines.is_empty() {
        return judge_equal_case(e, a, b, alt_problems);
    }
    let (ia, ka) = hard(a);
    let (ib, kb) = hard(b);
    let indet: BTreeSet<_> = ka.union(&kb).copied().collect();
    let mut got: BTreeSet<Expect> = ia.union(&ib).cloned().map(Expect::Indeterminate).collect();
    let db_after = declared_after_step1a(a, b);
    let keys: BTreeSet<_> =
        a.units.keys().chain(b.units.keys()).chain(db_after.keys()).copied().collect();
    for k in keys.iter().filter(|k| !indet.contains(k)) {
        let mut da = declared(a, k);
        da.sort_unstable();
        let db = db_after.get(k).cloned().unwrap_or_default();
        let name = if a.units.contains_key(k) { a.name(k) } else { b.name(k) };
        match (da.is_empty(), db.is_empty()) {
            (true, true) => {}
            (false, true) => {
                got.insert(Expect::Removed(name));
            }
            (true, false) => {
                got.insert(Expect::Added(name));
            }
            (false, false) => {
                if da != db {
                    got.insert(Expect::Changed(name));
                }
            }
        }
    }
    let skipped: BTreeSet<String> = ia.union(&ib).cloned().collect();
    let dd: BTreeSet<Expect> = common::derived_differences(a, b)
        .into_iter()
        .filter(|x| !skipped.contains(x.name()))
        .collect();
    if e.exact {
        got.extend(dd);
    } else {
        for line in lines.iter().filter(|l| l.is_derived()) {
            let n = line.name().to_owned();
            let holds = match line {
                Expect::DerivedAdded(_) | Expect::DerivedRemoved(_) => dd.contains(line),
                _ => [
                    Expect::DerivedAdded(n.clone()),
                    Expect::DerivedRemoved(n.clone()),
                    Expect::DerivedChanged(n),
                ]
                .iter()
                .any(|x| dd.contains(x)),
            };
            if holds {
                got.insert(line.clone());
            }
        }
    }
    let mut problems = common::pairs::judge_names(&e.lines, a, b, false);
    problems.extend(alt_problems);
    if got != lines {
        let missing: Vec<String> = lines.difference(&got).map(Expect::line).collect();
        let extra: Vec<String> = got.difference(&lines).map(Expect::line).collect();
        problems
            .push(format!("expected but not seen: {missing:?}\nseen but not expected: {extra:?}"));
    }
    if problems.is_empty() { Ok(()) } else { Err(problems.join("\n")) }
}

/// One case: its table, its two sides, the judgment and the counts, under
/// each of its ownerships (`readonly.txt`: the listed files read-only by
/// `expect.txt`, every file owned by `expect-owned.txt`; else every file
/// owned by `expect.txt`).
fn case(dir: &Path) -> Result<(), String> {
    let (pre, a) = common::with_side(dir, Side::A, |input| {
        let recs = records(input, &RuleTable::empty(), ReadOnly::EVERY_FILE, &[], &[], &[]);
        (recs, digest_under(input, &RuleTable::empty(), ReadOnly::EVERY_FILE, &[], &[]))
    })?;
    let pre = pre.map_err(|x| format!("records of the pre-image: {x}"))?;
    let a = common::digested(a);
    let (readonly, rebuilt) = (readonly_of(dir)?, rebuilt_of(dir)?);
    for f in ["expect-undeclared.txt", "expect-as-owned.txt"] {
        if rebuilt.is_none() && dir.join(f).is_file() {
            return Err(format!("{f} in a case without rebuilt.txt"));
        }
    }
    if (readonly.is_none() || rebuilt.is_some()) && dir.join("rebuilt-differs.txt").is_file() {
        return Err(
            "rebuilt-differs.txt in a case without readonly.txt, or with rebuilt.txt".into()
        );
    }
    let runs: Vec<(Own, &str)> = match (&readonly, &rebuilt) {
        (None, None) => vec![(Own::All, "expect.txt")],
        (Some(l), None) => {
            if !dir.join("expect-owned.txt").is_file() {
                return Err("a case with readonly.txt has an expect-owned.txt".into());
            }
            vec![(Own::Listed(l.clone()), "expect.txt"), (Own::All, "expect-owned.txt")]
        }
        (ro, Some(b)) => {
            let ro = ro.clone().unwrap_or_default();
            if let Some(n) = b.iter().find(|n| ro.contains(n)) {
                return Err(format!("`{n}` is in readonly.txt and in rebuilt.txt"));
            }
            for f in ["expect-undeclared.txt", "expect-owned.txt"] {
                if !dir.join(f).is_file() {
                    return Err(format!("a case with rebuilt.txt has an {f}"));
                }
            }
            let mut both = ro.clone();
            both.extend(b.iter().cloned());
            both.sort();
            vec![
                (Own::Rebuilt { readonly: ro, rebuilt: b.clone() }, "expect.txt"),
                (Own::Listed(both), "expect-undeclared.txt"),
                (Own::All, "expect-owned.txt"),
            ]
        }
    };
    let mut problems = Vec::new();
    for (i, (own, file)) in runs.iter().enumerate() {
        let e = expected(dir, file)?;
        if let Some(text) = &e.refused {
            return refused_side(dir, &pre, text);
        }
        if let Err(p) = one(dir, &pre, &a, &e, own, i == 0) {
            problems.push(format!("[{file}, {own:?}] {p}"));
        }
    }
    if let Err(p) = rebuilt_properties(dir, &pre, &a, readonly, rebuilt) {
        problems.push(p);
    }
    if problems.is_empty() { Ok(()) } else { Err(problems.join("\n")) }
}

/// P1 and P2 of the head of this file (WP-118 R3.3): moving the rebuilt
/// files to owned, or the read-only files to rebuilt, changes no digest
/// and no rule use, unless the case says why it does.
fn rebuilt_properties(
    dir: &Path,
    pre: &[Record],
    a: &Digested,
    readonly: Option<Vec<String>>,
    rebuilt: Option<Vec<String>>,
) -> Result<(), String> {
    // The digests and the rule use of `own`'s run.
    let run = |own: &Own| -> Result<Output, String> {
        post_side(dir, pre, &[], own, false).map(|p| p.digested.output)
    };
    let same = |x: &Output, y: &Output| {
        x.digests == y.digests && x.causes == y.causes && x.rule_use == y.rule_use
    };
    match (readonly, rebuilt) {
        (ro, Some(b)) => {
            let ro = ro.unwrap_or_default();
            let declared = Own::Rebuilt { readonly: ro.clone(), rebuilt: b };
            let as_owned = Own::Rebuilt { readonly: ro, rebuilt: Vec::new() };
            if dir.join("expect-as-owned.txt").is_file() {
                let e = expected(dir, "expect-as-owned.txt")?;
                return one(dir, pre, a, &e, &as_owned, false)
                    .map_err(|p| format!("[expect-as-owned.txt, {as_owned:?}] {p}"));
            }
            if !same(&run(&declared)?, &run(&as_owned)?) {
                return Err(format!(
                    "P1: the rebuilt files read as owned change the digests or the rule use \
                     ({as_owned:?}); a case where that is right has expect-as-owned.txt"
                ));
            }
            Ok(())
        }
        (Some(ro), None) => {
            let as_rebuilt = Own::Rebuilt { readonly: Vec::new(), rebuilt: ro };
            if let Ok(text) = std::fs::read_to_string(dir.join("rebuilt-differs.txt")) {
                let (reason, rest) = text.split_once('\n').unwrap_or((&text, ""));
                if !reason.contains("C language linkage") {
                    return Err(format!(
                        "rebuilt-differs.txt: the first line names no C language linkage: \
                         `{reason}`"
                    ));
                }
                let e = expected_text(rest, "rebuilt-differs.txt")?;
                return one(dir, pre, a, &e, &as_rebuilt, false)
                    .map_err(|p| format!("[rebuilt-differs.txt, {as_rebuilt:?}] {p}"));
            }
            if !same(&run(&as_rebuilt)?, &run(&Own::All)?) {
                return Err(format!(
                    "P2: the read-only files read as rebuilt do not give the digests or the \
                     rule use of every file owned ({as_rebuilt:?}); a case where that is right \
                     has rebuilt-differs.txt"
                ));
            }
            Ok(())
        }
        (None, None) => Ok(()),
    }
}

fn check_openings_and_surplus(e: &Expected, post: &Post, problems: &mut Vec<String>) {
    if !e.openings.is_empty() {
        let got_openings: BTreeSet<String> = post
            .digested
            .output
            .namespace_openings
            .iter()
            .map(|o| {
                assert!(
                    o.note().contains("add an owned opening `namespace "),
                    "F3 note should tell user to add the owned opening: {}",
                    o.note()
                );
                o.namespace.clone()
            })
            .collect();
        if got_openings != e.openings {
            problems.push(format!("openings: expected {:?}, got {:?}", e.openings, got_openings));
        }
    }
    for &(line, want) in &e.surplus {
        let Some((_, rule)) = post.table.rules.iter().find(|(l, _)| *l == line) else {
            problems.push(format!("`surplus {line}`: no rule on line {line} of rules.txt"));
            continue;
        };
        let idx = post.table.table.rules().iter().position(|r| r == rule).map(|i| i as u64);
        let got = post
            .digested
            .output
            .namespace_surplus
            .iter()
            .find(|s| Some(s.rule) == idx)
            .map_or(0, |s| s.references);
        if got != want {
            problems.push(format!("surplus {line}: expected {want}, got {got}"));
        }
    }
}

/// One ownership of a case, judged by `e`.
fn one(
    dir: &Path,
    pre: &[Record],
    a: &Digested,
    e: &Expected,
    own: &Own,
    properties: bool,
) -> Result<(), String> {
    let post = post_side(dir, pre, &e.uses, own, properties)?;
    let mut problems = Vec::new();
    let collisions = post
        .digested
        .output
        .counters
        .iter()
        .find(|c| c.name == "digest.collisions")
        .map_or(0, |c| c.value);
    if collisions != e.collisions {
        problems.push(format!("digest.collisions is {collisions}, expected {}", e.collisions));
    }
    if let Err(p) = judge(e, a, &post.digested) {
        problems.push(p);
    }
    check_openings_and_surplus(e, &post, &mut problems);
    if let Some(want) = &e.named
        && (*want != post.named.0 || post.named.1 != [0; 3])
    {
        problems.push(format!("named: expected {want:?}, the walk gave {:?}", post.named));
    }
    if let Some(want) = &e.kept
        && *want != post.kept
    {
        problems.push(format!("kept: expected {want:?}, the walk gave {:?}", post.kept));
    }
    // An equal case under rules that would be equal without them shows
    // nothing of the rules, unless `rules.txt` says so (`# vacuous`).
    let vacuous_ok = std::fs::read_to_string(dir.join("rules.txt"))
        .is_ok_and(|t| t.lines().any(|l| l.trim() == "# vacuous"));
    if e.lines.is_empty()
        && !vacuous_ok
        && post.unruled.as_ref().is_some_and(|u| u.digests == a.output.digests)
    {
        problems.push("vacuous: the post-image without its rules is equal already".into());
    }
    // WP-118: the `relied` and `declares` lines, in every run (no line
    // means none).
    if post.rebuilt != e.rebuilt {
        let missing: Vec<&String> = e.rebuilt.difference(&post.rebuilt).collect();
        let extra: Vec<&String> = post.rebuilt.difference(&e.rebuilt).collect();
        problems.push(format!(
            "rebuilt lines: expected but not given: {missing:?}; given but not expected: {extra:?}"
        ));
    }
    for (w, g) in e.uses.iter().zip(&post.uses) {
        if w != g {
            problems.push(format!(
                "use {}: expected via {} direct {} kept_via {}, counted via {} direct {} \
                 kept_via {}",
                w.line, w.via, w.direct, w.kept_via, g.via, g.direct, g.kept_via
            ));
        }
    }
    let lists = list_lines(&post.digested.output);
    let o = &post.digested.output;
    if !o.made.windows(2).all(|w| w[0] < w[1]) || !o.fixed.windows(2).all(|w| w[0] < w[1]) {
        problems.push("the lists are not strictly ascending".into());
    }
    if let Some(want) = &e.lists
        && *want != lists
    {
        problems.push(format!(
            "lists: expected\n  {}\nthe walk gave\n  {}",
            if want.is_empty() { "lists empty".to_owned() } else { want.join("\n  ") },
            if lists.is_empty() { "lists empty".to_owned() } else { lists.join("\n  ") }
        ));
    }
    if std::env::var_os("SLIP_DIGEST_DUMP").is_some() {
        for l in &lists {
            eprintln!("  lists {} {own:?}: {l}", common::rel(dir));
        }
        eprintln!("--- {}: {} rules, {own:?}", common::rel(dir), post.table.rules.len());
        for (n, r) in &post.table.rules {
            eprintln!("  line {n}: {r:?}");
        }
        for (side, d) in [("A", a), ("B", &post.digested)] {
            for (k, v) in &d.units {
                for u in v {
                    eprintln!(
                        "  {side} {:?} {} {:?} flags={} {:?}",
                        u.class,
                        u.name,
                        &k.0[..4],
                        u.flags,
                        u.cause
                    );
                }
            }
        }
    }
    if problems.is_empty() { Ok(()) } else { Err(problems.join("\n")) }
}

/// The lists of ownership of `o` as `expect.txt` writes them (`made
/// <name>`, `made <name> no-post`, `fixed T|M <name>`), in their order.
fn list_lines(o: &Output) -> Vec<String> {
    let mut out: Vec<String> = o
        .made
        .iter()
        .map(|m| {
            if m.post.is_some() {
                format!("made {}", m.name)
            } else {
                format!("made {} no-post", m.name)
            }
        })
        .collect();
    out.extend(o.fixed.iter().map(|f| {
        let t = match f.as_ {
            slip_digest::FixedAs::T => "T",
            slip_digest::FixedAs::M => "M",
            slip_digest::FixedAs::Unkeyable => "U",
        };
        format!("fixed {t} {}", f.name)
    }));
    out
}

/// Every case of `tests/rules/`.
#[test]
fn rules() {
    common::run_all("rules", case);
}

/// The post-image's output of case `dir` under its own ownership (the
/// listed files read-only if it has `readonly.txt`, else every file
/// owned): the observer the case stands for.
fn observer(dir: &Path) -> Output {
    let pre = common::with_side(dir, Side::A, |input| {
        records(input, &RuleTable::empty(), ReadOnly::EVERY_FILE, &[], &[], &[])
    })
    .unwrap()
    .unwrap();
    let own = match readonly_of(dir).unwrap() {
        Some(l) => Own::Listed(l),
        None => Own::All,
    };
    post_side(dir, &pre, &[], &own, false).unwrap().digested.output
}

fn observers_dir(name: &str) -> std::path::PathBuf {
    common::manifest().join("tests/rules/observers").join(name)
}

/// WP-118 A7 (R3.3): the same entity has the same key in an ordinary
/// observer and a unity observer (its main file rebuilt): `Mine`'s key id
/// under the rules is one over the two. With the glue undeclared
/// (read-only) the unity observer keeps `Mine` unmapped: another id. (The
/// precompiled-header observer, `-include` of a rebuilt file, needs a real
/// parse: the snippet front end refuses `-include`; `slip_cli`'s
/// `tests/rebuilt.rs` has it.)
#[test]
fn wp118_a7_one_key() {
    let key = |case: &str, undeclared: bool| -> slip_model::Digest {
        let dir = observers_dir(case);
        let pre = common::with_side(&dir, Side::A, |input| {
            records(input, &RuleTable::empty(), ReadOnly::EVERY_FILE, &[], &[], &[])
        })
        .unwrap()
        .unwrap();
        let rebuilt = rebuilt_of(&dir).unwrap().unwrap_or_default();
        let own = if undeclared {
            Own::Listed(rebuilt)
        } else {
            Own::Rebuilt { readonly: Vec::new(), rebuilt }
        };
        let o = post_side(&dir, &pre, &[], &own, false).unwrap().digested.output;
        let ids: BTreeSet<_> =
            o.names.iter().filter(|(_, n)| n == "acme::Mine").map(|(k, _)| *k).collect();
        assert_eq!(ids.len(), 1, "{case}: {ids:?}");
        ids.into_iter().next().unwrap()
    };
    let cases = ["wp118-a7-ordinary", "wp118-a7-unity"];
    let declared: BTreeSet<_> = cases.iter().map(|c| key(c, false)).collect();
    assert_eq!(declared.len(), 1, "one key id over the observers");
    let ordinary = key(cases[0], true);
    assert_eq!(ordinary, key(cases[0], false));
    for c in &cases[1..] {
        assert_ne!(key(c, true), ordinary, "{c}: undeclared glue keeps Mine unmapped");
    }
}

/// WP-146 stage 1: every entry of the lists of some cases, in full and in
/// the lists' order: its rule (made), its test (fixed), its name and its
/// place. In `places` the fixed entry `old::f()` is at its first
/// declaration in a read-only file (d.h, before e.h), not at its first
/// declaration (in the owned main file); in `f1-rename-x` the two made
/// entries have two rules.
#[test]
fn wp146_list_entries() {
    let place = |f: &[u8], l: u64, c: u64| format!("{}:{l}:{c}", String::from_utf8_lossy(f));
    let mut got = Vec::new();
    for case in ENTRIES_CASES {
        let o = observer(&observers_dir(case));
        for m in &o.made {
            got.push(format!(
                "{case}: made {} rule {} {}",
                m.name,
                m.rule,
                place(&m.file, m.line, m.column)
            ));
        }
        for f in &o.fixed {
            got.push(format!(
                "{case}: fixed {} {:?} {}",
                f.name,
                f.as_,
                place(&f.file, f.line, f.column)
            ));
        }
    }
    assert_eq!(got, ENTRIES, "\n{}", got.join("\n"));

    // WP-150 stage 2 (additive `Fixed.through`): S9's owned header entered
    // through a read-only includer names that includer; direct read-only
    // declarations (S1) and dependency-macro declarations (S18) leave it empty.
    let s9 = observer(&observers_dir("s9-u0"));
    assert_eq!(s9.fixed.len(), 1);
    assert!(
        s9.fixed[0].through.ends_with(b"ro_inc.h"),
        "expected ro_inc.h, got {:?}",
        String::from_utf8_lossy(&s9.fixed[0].through)
    );
    for case in ["s1-u0", "s18-dep-macro"] {
        let o = observer(&observers_dir(case));
        assert!(!o.fixed.is_empty(), "{case}");
        for f in &o.fixed {
            assert!(
                f.through.is_empty(),
                "{case}: unexpected through {:?}",
                String::from_utf8_lossy(&f.through)
            );
        }
    }
}

fn fixed_through_entries(
    files: &[(&str, &str)],
    readonly: &[&str],
) -> Vec<(String, String, String)> {
    use slip_model::keys::{KeyKind, Name, Parent, Rule};

    let rules = RuleTable::new(vec![Rule {
        parent: Parent::Root,
        kind: KeyKind::Namespace,
        name: Name::Identifier(b"fresh".to_vec()),
        disc: None,
        to_parent: Parent::Root,
        to_name: Name::Identifier(b"old".to_vec()),
    }])
    .unwrap();
    let snippet =
        slip_kiln::snippet::Snippet { files, main: "main.cpp", include: &[""], std: "c++20" };
    let extra = slip_kiln::snippet::Extra { args: &[], target: None, ..Default::default() };
    let ownership = Ownership {
        owned: vec![b"/s".to_vec()],
        readonly: readonly.iter().map(|r| format!("/s/{r}").into_bytes()).collect(),
        rebuilt: Vec::new(),
    };
    let (out, errors) = slip_kiln::snippet::parse_with(&snippet, &extra, |p| {
        let paths: Vec<Vec<u8>> = p
            .sm
            .file_ids()
            .map(|f| p.path(f).map(|s: &str| format!("/s/{s}").into_bytes()).unwrap_or_default())
            .collect();
        let (ast, sm, inclusions) = (p.ast, p.sm, p.inclusions());
        let out = std::thread::scope(|scope| {
            std::thread::Builder::new()
                .stack_size(slip_digest::STACK_SIZE)
                .spawn_scoped(scope, || {
                    let subject_path = |file: slip_kiln::kiln::source::FileId| -> Vec<u8> {
                        paths.get(file.index()).cloned().unwrap_or_default()
                    };
                    let ro = ReadOnlyFiles::new(Some(&ownership), sm, &subject_path);
                    let input = Input {
                        ast,
                        sm,
                        subject_path: &subject_path,
                        inclusions: Some(inclusions),
                    };
                    let options = Options {
                        rules: &rules,
                        read_only: ReadOnly::files(&ro),
                        existing: &[],
                        existing_local: &[],
                        existing_openings: &[],
                        detail: Detail::All,
                        names: false,
                        rule_use: true,
                        reach_net: false,
                        owned_lists: false,
                    };
                    slip_digest::digest(&input, &options)
                })
                .expect("walk thread")
                .join()
                .unwrap_or_else(|payload| std::panic::resume_unwind(payload))
        });
        (out, p.errors)
    })
    .expect("snippet parses");
    assert_eq!(errors, 0, "snippet had errors");
    let strip = |b: &[u8]| {
        let s = String::from_utf8_lossy(b);
        s.strip_prefix("/s/").unwrap_or(&s).to_owned()
    };
    out.fixed.into_iter().map(|f| (f.name, strip(&f.file), strip(&f.through))).collect()
}

/// WP-150 stage 2 fix round 1 (SF1 #1-#5): `Fixed.through` include-chain rules:
/// 1. Unguarded owned header reached through two read-only chains gives the
///    first read-only includer, and flips when the include order is reversed.
/// 2. A read-only file included through another read-only file gives empty `through`.
/// 3. Nested read-only includers (`dep/outer.h -> dep/inner.h -> own/...`,
///    including through an intermediate owned header) give the nearest
///    read-only includer (`dep/inner.h`).
/// 4. With `#pragma once`, the first read-only chain wins (both orders).
/// 5. `through` is taken from the fixed entry's own declaration (`first_read_only`),
///    not the entity's first declaration (`representative`).
#[test]
fn wp150_stage2_fixed_through_chains() {
    let want = |name: &str, file: &str, through: &str| {
        vec![(name.to_owned(), file.to_owned(), through.to_owned())]
    };
    let r1 = "#include \"../own/h.h\"\n";
    let r2 = "#include \"../own/h.h\"\n";
    let m12 = "#include \"dep/r1.h\"\n#include \"dep/r2.h\"\nint a = fresh::f(1);\n";
    let m21 = "#include \"dep/r2.h\"\n#include \"dep/r1.h\"\nint a = fresh::f(1);\n";

    // 1. Unguarded owned header reached through two read-only chains (both orders).
    let unguarded = "namespace fresh { int f(int); }\n";
    assert_eq!(
        fixed_through_entries(
            &[("own/h.h", unguarded), ("dep/r1.h", r1), ("dep/r2.h", r2), ("main.cpp", m12)],
            &["dep"],
        ),
        want("fresh::f(int)", "own/h.h", "dep/r1.h"),
    );
    assert_eq!(
        fixed_through_entries(
            &[("own/h.h", unguarded), ("dep/r1.h", r1), ("dep/r2.h", r2), ("main.cpp", m21)],
            &["dep"],
        ),
        want("fresh::f(int)", "own/h.h", "dep/r2.h"),
    );

    // 2. Read-only file included through a read-only file gives empty `through`.
    assert_eq!(
        fixed_through_entries(
            &[
                ("dep/inner.h", "namespace old { int h(int); }\n"),
                ("dep/outer.h", "#include \"inner.h\"\n"),
                ("main.cpp", "#include \"dep/outer.h\"\nint r = old::h(1);\n"),
            ],
            &["dep"],
        ),
        want("old::h(int)", "dep/inner.h", ""),
    );

    // 3. Nested read-only includers give the nearest read-only includer
    //    (both directly and across an intermediate owned header).
    assert_eq!(
        fixed_through_entries(
            &[
                ("own/h.h", "namespace fresh { int g(int); }\n"),
                ("dep/inner.h", "#include \"../own/h.h\"\n"),
                ("dep/outer.h", "#include \"inner.h\"\n"),
                ("main.cpp", "#include \"dep/outer.h\"\nint r = fresh::g(1);\n"),
            ],
            &["dep"],
        ),
        want("fresh::g(int)", "own/h.h", "dep/inner.h"),
    );
    assert_eq!(
        fixed_through_entries(
            &[
                ("own/leaf.h", "namespace fresh { int g(int); }\n"),
                ("own/mid.h", "#include \"leaf.h\"\n"),
                ("dep/inner.h", "#include \"../own/mid.h\"\n"),
                ("dep/outer.h", "#include \"inner.h\"\n"),
                ("main.cpp", "#include \"dep/outer.h\"\nint r = fresh::g(1);\n"),
            ],
            &["dep"],
        ),
        want("fresh::g(int)", "own/leaf.h", "dep/inner.h"),
    );

    // 4. With `#pragma once`, the first chain wins (both orders).
    let once_hdr = "#pragma once\nnamespace fresh { int f(int); }\n";
    assert_eq!(
        fixed_through_entries(
            &[("own/h.h", once_hdr), ("dep/r1.h", r1), ("dep/r2.h", r2), ("main.cpp", m12)],
            &["dep"],
        ),
        want("fresh::f(int)", "own/h.h", "dep/r1.h"),
    );
    assert_eq!(
        fixed_through_entries(
            &[("own/h.h", once_hdr), ("dep/r1.h", r1), ("dep/r2.h", r2), ("main.cpp", m21)],
            &["dep"],
        ),
        want("fresh::f(int)", "own/h.h", "dep/r2.h"),
    );

    // 5. `through` is taken from the fixed entry's own declaration (`first_read_only`),
    //    not the entity's first declaration (`representative` in owned `own/fwd.h`).
    assert_eq!(
        fixed_through_entries(
            &[
                ("own/fwd.h", "namespace fresh { int f(int); }\n"),
                ("own/via.h", "namespace fresh { int f(int); }\n"),
                ("dep/ro.h", "#include \"../own/via.h\"\n"),
                (
                    "main.cpp",
                    "#include \"own/fwd.h\"\n#include \"dep/ro.h\"\nint a = fresh::f(1);\n",
                ),
            ],
            &["dep"],
        ),
        want("fresh::f(int)", "own/via.h", "dep/ro.h"),
    );
}

/// WP-144 (§3(b), section 34): on `existing/shared-detail`, the staying
/// namespaces `acme` and `acme::detail` keep their own units under their
/// own names, their moved parts are named `legacy (the moved part of acme)`
/// and `legacy::detail (the moved part of acme::detail)`, and
/// `Output::existing_use` records the matched entry.
#[test]
fn wp144_shared_detail_view_name_and_existing_use() {
    let dir = common::manifest().join("tests/rules/existing/shared-detail");
    let pre = common::with_side(&dir, Side::A, |input| {
        records(input, &RuleTable::empty(), ReadOnly::EVERY_FILE, &[], &[], &[])
    })
    .unwrap()
    .unwrap();
    let o = post_side(&dir, &pre, &[], &Own::All, false).unwrap().digested.output;
    let names: BTreeSet<&str> = o.names.iter().map(|(_, n)| n.as_str()).collect();
    for want in [
        "acme",
        "legacy (the moved part of acme)",
        "acme::detail",
        "legacy::detail (the moved part of acme::detail)",
    ] {
        assert!(names.contains(want), "missing `{want}` in {names:?}");
    }
    assert_eq!(o.existing_use, slip_model::ExistingUse { existing: vec![0], local: Vec::new() });
    // Existing program-wide entities appear as WP-146 `fixed` `M` entries.
    assert!(
        o.fixed.iter().any(|f| f.name == "acme::detail::x()" && f.as_ == slip_digest::FixedAs::M),
        "expected fixed M for acme::detail::x(), got: {:?}",
        o.fixed
    );
}

/// WP-172 S1: on `existing/hidden-friend-of-existing-template-instances-listed`
/// the instantiated friends `acme::hf(acme::S<int>)` and `acme::operator==`
/// are existing through `acme::S`, the class template whose instantiation
/// declared them, and not through their own entries: `existing_use` holds
/// the entries of `acme::S` and `acme::si` alone. The friends' entries are
/// unused (the report lists them, and no verdict changes, `spec/verify.md`
/// §9.2), as no list carries such an entity (Probe P3 leaves them out).
#[test]
fn wp172_instantiated_friend_entries_unused() {
    let dir = common::manifest()
        .join("tests/rules/existing/hidden-friend-of-existing-template-instances-listed");
    let pre = common::with_side(&dir, Side::A, |input| {
        records(input, &RuleTable::empty(), ReadOnly::EVERY_FILE, &[], &[], &[])
    })
    .unwrap()
    .unwrap();
    let plain = common::with_side(&dir, Side::B, |input| {
        records(input, &RuleTable::empty(), ReadOnly::EVERY_FILE, &[], &[], &[])
    })
    .unwrap()
    .unwrap();
    let (existing, _) = existing_of(&dir, &pre, &plain).unwrap();
    assert_eq!(existing.len(), 4, "{existing:?}");
    let index = |name: &str| {
        let id = pre.iter().find(|r| r.name == name).unwrap_or_else(|| panic!("{name}")).id;
        existing.binary_search(&id).unwrap() as u64
    };
    let mut want = vec![index("acme::S"), index("acme::si")];
    want.sort_unstable();
    let o = post_side(&dir, &pre, &[], &Own::All, false).unwrap().digested.output;
    assert_eq!(o.existing_use, slip_model::ExistingUse { existing: want, local: Vec::new() });
}

/// WP-144 M1: a dep-opened namespace listed whole in `existing` (even with no
/// owned members of its own) sets `stays` (propagating to `acme`, naming its
/// view unit `legacy (the moved part of acme)`) and records `existing_use`.
#[test]
fn wp144_dep_opened_listed_namespace_stays_and_existing_use() {
    let dir = common::manifest().join("tests/rules/existing/whole-namespace-dep-opened-dep-only");
    let pre = common::with_side(&dir, Side::A, |input| {
        records(input, &RuleTable::empty(), ReadOnly::EVERY_FILE, &[], &[], &[])
    })
    .unwrap()
    .unwrap();
    let ro = readonly_of(&dir).unwrap().expect("readonly.txt");
    let o = post_side(&dir, &pre, &[], &Own::Listed(ro), false).unwrap().digested.output;
    let names: BTreeSet<&str> = o.names.iter().map(|(_, n)| n.as_str()).collect();
    assert!(
        names.contains("legacy (the moved part of acme)"),
        "expected `(the moved part of acme)` in {names:?}"
    );
    assert!(
        !names.iter().any(|n| n.contains("legacy::newlib")),
        "no mapped view unit for listed acme::newlib: {names:?}"
    );
    assert_eq!(o.existing_use, slip_model::ExistingUse { existing: vec![0], local: Vec::new() });
}

/// WP-144 SF1: a probe abort on a using-directive (`using namespace n1::...::n199;`,
/// where `n1..n199` and `n199::sym` fit within `DEPTH_LIMIT = 200` while the
/// content-keyed directive enters `key` + `decl_stream` + `n199` = 201 > `DEPTH_LIMIT`,
/// making `probe_u(d)` abort deterministically at `DEPTH_LIMIT`):
/// - (A) When `acme`'s classification (`stays`) depends on the directive, the
///   directive, `acme`, and clean `acme::g()` are indeterminate (not `other`).
/// - (B) When `acme` is cleanly decided (`existing_local` `acme::s()` and clean
///   `acme::g()`), ONLY the directive is indeterminate — `acme`, `acme::s()`,
///   `acme::g()`, and `ok()` are clean.
/// - (C) When `acme` is cleanly decided and an R1 lookup `acme::sym(t)` routes
///   through the aborted directive, `call_r1(T)` absorbs `dir_cause` via `route`
///   while `acme`, `acme::s()`, `acme::g()`, and `ok()` remain clean.
#[test]
#[allow(clippy::too_many_lines, reason = "3-case using-directive probe-abort propagation test")]
fn wp144_probe_abort_on_using_directive() {
    use slip_model::declared::ExistingLocal;
    use slip_model::keys::{KeyKind, Name, Parent, Rule, RuleTable};
    use std::fmt::Write as _;

    let mut deep_ns = String::new();
    let mut target = String::new();
    for i in 1..=199 {
        writeln!(deep_ns, "namespace n{i} {{").unwrap();
        if i > 1 {
            target.push_str("::");
        }
        write!(target, "n{i}").unwrap();
    }
    writeln!(deep_ns, "int sym(int); int sym(double);").unwrap();
    for _ in 1..=199 {
        deep_ns.push_str("}\n");
    }

    let rule = Rule {
        kind: KeyKind::Namespace,
        parent: Parent::Root,
        name: Name::Identifier(b"acme".to_vec()),
        disc: None,
        to_parent: Parent::Root,
        to_name: Name::Identifier(b"legacy".to_vec()),
    };
    let table = RuleTable::new(vec![rule]).unwrap();

    let run_case = |src: &str, existing_local_name: &str| -> BTreeSet<String> {
        let src = src.to_owned();
        let existing_local_name = existing_local_name.to_owned();
        let table = table.clone();
        std::thread::Builder::new()
            .stack_size(slip_digest::STACK_SIZE)
            .spawn(move || {
                let files = [("main.cpp", src.as_str())];
                let snippet = slip_kiln::snippet::Snippet {
                    files: &files,
                    main: "main.cpp",
                    include: &[""],
                    std: "c++20",
                };
                // With the written-reference table, as every digested
                // parse (WP-156): without it `<order>`'s operand unit is
                // `kiln/written-refs-not-recorded`.
                slip_kiln::snippet::parse_with_tables(
                    &snippet,
                    &slip_kiln::snippet::Extra::default(),
                    |p| {
                        let path =
                            |f| p.path(f).map(|s: &str| s.as_bytes().to_vec()).unwrap_or_default();
                        let input = Input {
                            ast: p.ast,
                            sm: p.sm,
                            subject_path: &path,
                            inclusions: Some(p.inclusions()),
                        };
                        let plain = records(
                            &input,
                            &RuleTable::empty(),
                            ReadOnly::EVERY_FILE,
                            &[],
                            &[],
                            &[],
                        )
                        .unwrap();
                        let key = plain
                            .iter()
                            .find(|r| r.name == existing_local_name)
                            .unwrap_or_else(|| panic!("missing {existing_local_name}"))
                            .id;
                        let local = vec![ExistingLocal { key, file: b"main.cpp".to_vec() }];
                        let out = digest_under(&input, &table, ReadOnly::NO_FILE, &[], &local);
                        let d = common::digested(out);
                        let (indet, _) = hard(&d);
                        indet
                    },
                )
                .expect("snippet parses")
            })
            .unwrap()
            .join()
            .unwrap()
    };

    // (A) `acme` has no clean existing member (`other::s()` is in `existing_local`):
    // `acme`'s `stays` depends on the aborted directive.
    let src_a = format!(
        "{deep_ns}\
         namespace other {{ static int s() {{ return 1; }} }}\n\
         namespace acme {{\n\
           using namespace {target};\n\
           int g() {{ return 2; }}\n\
         }}\n\
         int ok() {{ return other::s(); }}\n"
    );
    let indet_a = run_case(&src_a, "other::s()");
    assert!(
        indet_a.iter().any(|n| n.starts_with("acme::<using_directive ")),
        "A: expected directive indeterminate, got: {indet_a:?}"
    );
    assert!(
        indet_a.contains("acme") && indet_a.contains("acme::g()"),
        "A: expected acme and acme::g() indeterminate, got: {indet_a:?}"
    );
    assert!(
        !indet_a.contains("other") && !indet_a.contains("other::s()") && !indet_a.contains("ok()"),
        "A: unrelated units must not be indeterminate, got: {indet_a:?}"
    );

    // (B) `acme` is cleanly decided (`acme::s()` in `existing_local`, clean `acme::g()`),
    // no R1 lookup through the directive: ONLY the directive is indeterminate.
    let src_b = format!(
        "{deep_ns}\
         namespace acme {{\n\
           static int s() {{ return 1; }}\n\
           int g() {{ return 2; }}\n\
           using namespace {target};\n\
         }}\n\
         int ok() {{ return acme::s() + acme::g(); }}\n"
    );
    let indet_b = run_case(&src_b, "acme::s()");
    assert_eq!(indet_b.len(), 1, "B: expected ONLY directive indeterminate, got: {indet_b:?}");
    assert!(
        indet_b.iter().next().unwrap().starts_with("acme::<using_directive "),
        "B: expected directive indeterminate, got: {indet_b:?}"
    );

    // (C) `acme` is cleanly decided, WITH an R1 lookup `acme::sym(t)` routed through the
    // aborted directive: directive AND `call_r1` are indeterminate, `acme`/`s`/`g`/`ok` are not.
    let src_c = format!(
        "{deep_ns}\
         namespace acme {{\n\
           static int s() {{ return 1; }}\n\
           int g() {{ return 2; }}\n\
           using namespace {target};\n\
         }}\n\
         template <class T> int call_r1(T t) {{ return acme::sym(t); }}\n\
         int ok() {{ return acme::s() + acme::g(); }}\n"
    );
    let indet_c = run_case(&src_c, "acme::s()");
    assert_eq!(indet_c.len(), 2, "C: expected directive + call_r1 indeterminate, got: {indet_c:?}");
    assert!(
        indet_c.iter().any(|n| n.starts_with("acme::<using_directive ")),
        "C: expected directive indeterminate, got: {indet_c:?}"
    );
    assert!(
        indet_c.contains("template <class> int call_r1(type-parameter-0-0)"),
        "C: expected call_r1 indeterminate via route dir_cause, got: {indet_c:?}"
    );
}

/// WP-144 3rd-review N6 & N12 (fail-open mutations on `dirs` / `route`):
/// - (1) Clean owned directive into `target`, followed by an aborted owned
///   directive into `n1::...::n205` (which re-exports `target`, so both reach
///   `target`): `clean[1]` is true while `clean[0]` is false, so `route` must
///   still return `dir_cause` (kills N12: `clean[0] && clean[1]` ->
///   `clean[0] || clean[1]`).
/// - (2) Aborted owned directive into `n1::...::n205` BEFORE `m1..m205` warm
///   `probe_memos.views`, followed by a clean owned directive to the SAME
///   `n1::...::n205` AFTER `m1..m205`: `record_dir` hits the existing slot
///   `(n205, true, Some(TOO_DEEP))` with `dir_cause = None` and must keep
///   `Some(TOO_DEEP)` (kills `slot.2 = dir_cause`).
/// - (3) Clean read-only directive (`dep.h`, view `false`) + aborted owned
///   directive (`main.cpp`, view `true`): `clean[0]` is true while `clean[1]`
///   is false, so `route` must still return `dir_cause` (kills N12 and kills
///   setting `clean[own]` when `cause.is_some()`).
/// - (4) Clean read-only directive (`dep.h`, view `false`, `clean[0] = true`)
///   and clean owned directive to `target` (`clean[1] = true`) plus aborted owned
///   directive to `n1::...::n205` (which re-exports `target`): both views are
///   cleanly routed, so `call_r1` is NOT indeterminate (kills dropping
///   `if clean[0] && clean[1] { None }`).
#[test]
#[allow(clippy::too_many_lines, reason = "4-case directive merging and route-cause test")]
fn wp144_probe_abort_clean_and_aborted_directives() {
    use slip_model::declared::ExistingLocal;
    use slip_model::keys::{KeyKind, Name, Parent, Rule, RuleTable};
    use std::fmt::Write as _;

    let mut deep_ns = String::new();
    let mut deep_target = String::new();
    for i in 1..=205 {
        writeln!(deep_ns, "namespace n{i} {{").unwrap();
        if i > 1 {
            deep_target.push_str("::");
        }
        write!(deep_target, "n{i}").unwrap();
    }
    writeln!(deep_ns, "using namespace ::target;").unwrap();
    for _ in 1..=205 {
        deep_ns.push_str("}\n");
    }

    // Reopenings of `n1..n205` with local `static` members to warm
    // `probe_memos.views` in ascending order during Pass 2.
    let mut warm_deep = String::new();
    for i in 1..=205 {
        for j in 1..=i {
            write!(warm_deep, "namespace n{j} {{ ").unwrap();
        }
        write!(warm_deep, "static int w{i}() {{ return {i}; }}").unwrap();
        for _ in 1..=i {
            warm_deep.push_str(" }");
        }
        warm_deep.push('\n');
    }

    let rule = Rule {
        kind: KeyKind::Namespace,
        parent: Parent::Root,
        name: Name::Identifier(b"acme".to_vec()),
        disc: None,
        to_parent: Parent::Root,
        to_name: Name::Identifier(b"legacy".to_vec()),
    };
    let table = RuleTable::new(vec![rule]).unwrap();

    let run_case = |dep_h: Option<String>, main_cpp: String| -> BTreeSet<String> {
        let table = table.clone();
        std::thread::Builder::new()
            .stack_size(slip_digest::STACK_SIZE)
            .spawn(move || {
                let mut files: Vec<(&str, &str)> = Vec::new();
                if let Some(ref h) = dep_h {
                    files.push(("dep.h", h.as_str()));
                }
                files.push(("main.cpp", main_cpp.as_str()));
                let snippet = slip_kiln::snippet::Snippet {
                    files: &files,
                    main: "main.cpp",
                    include: &[""],
                    std: "c++20",
                };
                // With the written-reference table, as every digested parse
                // (WP-156): without it `<order>::<operands>` is
                // `kiln/written-refs-not-recorded`.
                let extra = slip_kiln::snippet::Extra::default();
                slip_kiln::snippet::parse_with_tables(&snippet, &extra, |p| {
                    let path =
                        |f| p.path(f).map(|s: &str| s.as_bytes().to_vec()).unwrap_or_default();
                    let input = Input {
                        ast: p.ast,
                        sm: p.sm,
                        subject_path: &path,
                        inclusions: Some(p.inclusions()),
                    };
                    let plain =
                        records(&input, &RuleTable::empty(), ReadOnly::EVERY_FILE, &[], &[], &[])
                            .unwrap();
                    let key =
                        plain.iter().find(|r| r.name == "acme::s()").expect("missing acme::s()").id;
                    let local = vec![ExistingLocal { key, file: b"main.cpp".to_vec() }];
                    let own = if dep_h.is_some() {
                        Own::Listed(vec!["dep.h".to_owned()])
                    } else {
                        Own::All
                    };
                    with_own(&input, &own, |ro| {
                        let out = digest_under(&input, &table, ro, &[], &local);
                        let d = common::digested(out);
                        let (indet, _) = hard(&d);
                        indet
                    })
                })
                .expect("snippet parses")
            })
            .unwrap()
            .join()
            .unwrap()
    };

    // (1) Clean owned directive into `target` (`clean[1] = true`), followed by
    // aborted owned directive into `n1::...::n205` (which re-exports `target`):
    // kills N12 (`clean[0] && clean[1]` -> `clean[0] || clean[1]`).
    let src_1 = format!(
        "namespace target {{ int sym(int); int sym(double); }}\n\
         {deep_ns}\
         namespace acme {{\n\
           static int s() {{ return 1; }}\n\
           int g() {{ return 2; }}\n\
           using namespace target;\n\
           using namespace {deep_target};\n\
         }}\n\
         template <class T> int call_r1(T t) {{ return acme::sym(t); }}\n\
         int ok() {{ return acme::s() + acme::g(); }}\n"
    );
    let indet_1 = run_case(None, src_1);
    assert!(
        indet_1.contains("template <class> int call_r1(type-parameter-0-0)"),
        "1 (N12): expected call_r1 indeterminate, got: {indet_1:?}"
    );
    assert!(
        !indet_1.contains("acme") && !indet_1.contains("ok()"),
        "1 (N12): acme and ok() must stay clean, got: {indet_1:?}"
    );

    // (2) Aborted owned directive to `n1::...::n205` BEFORE `warm_deep`, then
    // clean owned directive to the SAME `n1::...::n205` AFTER `warm_deep`:
    // hits the same `(n205, true)` slot in `dirs[acme]` with `Some(TOO_DEEP)`
    // then `None` (kills overwriting `slot.2 = dir_cause`).
    let src_2 = format!(
        "namespace target {{ int sym(int); int sym(double); }}\n\
         {deep_ns}\
         namespace acme {{\n\
           static int s() {{ return 1; }}\n\
           int g() {{ return 2; }}\n\
           using namespace {deep_target};\n\
         }}\n\
         {warm_deep}\
         namespace acme {{\n\
           using namespace {deep_target};\n\
         }}\n\
         template <class T> int call_r1(T t) {{ return acme::sym(t); }}\n\
         int ok() {{ return acme::s() + acme::g(); }}\n"
    );
    let indet_2 = run_case(None, src_2);
    assert!(
        indet_2.contains("template <class> int call_r1(type-parameter-0-0)"),
        "2 (N6 reverse): expected call_r1 indeterminate, got: {indet_2:?}"
    );

    // (3) Clean read-only directive (`dep.h`, `clean[0] = true`) + aborted
    // owned directive (`main.cpp`, view `true`): kills N12 (`clean[0] || clean[1]`)
    // and kills setting `clean[own]` unconditionally when `cause.is_some()`.
    let dep_3 = "namespace target { int sym(int); int sym(double); }\n\
                 namespace acme { using namespace target; }\n"
        .to_owned();
    let src_3 = format!(
        "#include \"dep.h\"\n\
         {deep_ns}\
         namespace acme {{\n\
           static int s() {{ return 1; }}\n\
           int g() {{ return 2; }}\n\
           using namespace {deep_target};\n\
         }}\n\
         template <class T> int call_r1(T t) {{ return acme::sym(t); }}\n\
         int ok() {{ return acme::s() + acme::g(); }}\n"
    );
    let indet_3 = run_case(Some(dep_3.clone()), src_3);
    assert!(
        indet_3.contains("template <class> int call_r1(type-parameter-0-0)"),
        "3 (N12 ro+aborted): expected call_r1 indeterminate, got: {indet_3:?}"
    );

    // (4) Clean read-only directive (`clean[0] = true`) + clean owned directive
    // to `target` (`clean[1] = true`) + aborted owned directive to `deep_target`:
    // both views are cleanly routed -> `call_r1` is NOT indeterminate!
    let src_4 = format!(
        "#include \"dep.h\"\n\
         {deep_ns}\
         namespace acme {{\n\
           static int s() {{ return 1; }}\n\
           int g() {{ return 2; }}\n\
           using namespace target;\n\
           using namespace {deep_target};\n\
         }}\n\
         template <class T> int call_r1(T t) {{ return acme::sym(t); }}\n\
         int ok() {{ return acme::s() + acme::g(); }}\n"
    );
    let indet_4 = run_case(Some(dep_3), src_4);
    assert!(
        !indet_4.contains("template <class> int call_r1(type-parameter-0-0)"),
        "4 (both clean): expected call_r1 CLEAN, got: {indet_4:?}"
    );
}

/// WP-144 3rd-review E, K, M: a namespace nested >200 deep inside unnamed
/// namespaces (so `probe_memos.views` stays cold during `ns_table` Pass 1 and
/// `listed_res(target)` genuinely hits `DEPTH_LIMIT`):
/// - (1) Unlisted `acme` containing 201 unnamed -> `namespace target {}`, with
///   `relocate legacy => :: acme`, `relocate acme => :: modern`, and R2
///   `r2_user::<using_directive modern>`: `target`'s `listed_cause` propagates
///   upward via `stays_cause` (making `acme` indeterminate, kills E / `stays_cause`)
///   and via `holds0_cause` (making `r2_user::<using_directive modern>`
///   indeterminate via `ByKey::key_causes`, kills K / `holds0_cause`).
/// - (2) `acme` opened in `dep.h` with clean `acme::x()` existing, NO clean
///   mapped member, and 201 unnamed -> `namespace target { extern "C" void cf(); }`:
///   `n_cause` on the C-linkage decl sets `target.holds1_cause`, propagating
///   upward to `acme` so `legacy (the moved part of acme)` is indeterminate.
/// - (3) `dep.h` opens 201 unnamed -> `namespace target {}` (`target.owned == false`,
///   so `own_view_cause == None`), while `other::y()` is in `existing`:
///   forward walk warms `w.keys` for `u1..u201`, so `target`'s own key forms
///   cleanly EXCEPT for `i.listed_cause` at `ns_refs.rs:828` (kills M).
/// - (4) `acme` itself IS listed in `existing` (`acme` at depth 1) with 201
///   unnamed -> `namespace target { int g() { return 1; } }`: `p_listed` clears
///   `direct_cause` in `listed_res`, so `acme` and `target` are NOT indeterminate.
#[test]
#[allow(clippy::too_many_lines, reason = "4-case 200-deep listed namespace probe-abort test")]
fn wp144_probe_abort_deep_namespace_listed() {
    use slip_model::keys::{KeyKind, Name, Parent, Rule, RuleTable};
    use std::fmt::Write as _;

    let make_deep = |inner: &str| -> String {
        let mut s = String::new();
        for _ in 0..201 {
            s.push_str("namespace {\n");
        }
        writeln!(s, "namespace target {{ {inner} }}").unwrap();
        for _ in 0..201 {
            s.push_str("}\n");
        }
        s
    };

    let rule_acme = Rule {
        kind: KeyKind::Namespace,
        parent: Parent::Root,
        name: Name::Identifier(b"acme".to_vec()),
        disc: None,
        to_parent: Parent::Root,
        to_name: Name::Identifier(b"legacy".to_vec()),
    };
    let rule_modern = Rule {
        kind: KeyKind::Namespace,
        parent: Parent::Root,
        name: Name::Identifier(b"modern".to_vec()),
        disc: None,
        to_parent: Parent::Root,
        to_name: Name::Identifier(b"acme".to_vec()),
    };

    let run_deep = |dep_h: Option<String>,
                    main_cpp: String,
                    rules: RuleTable,
                    existing_name: &str|
     -> BTreeSet<String> {
        let existing_name = existing_name.to_owned();
        std::thread::Builder::new()
            .stack_size(slip_digest::STACK_SIZE)
            .spawn(move || {
                let mut files: Vec<(&str, &str)> = Vec::new();
                if let Some(ref h) = dep_h {
                    files.push(("dep.h", h.as_str()));
                }
                files.push(("main.cpp", main_cpp.as_str()));
                let snippet = slip_kiln::snippet::Snippet {
                    files: &files,
                    main: "main.cpp",
                    include: &[""],
                    std: "c++20",
                };
                // With the written-reference table, as every digested parse
                // (WP-156): without it `<order>::<operands>` is
                // `kiln/written-refs-not-recorded`.
                let extra = slip_kiln::snippet::Extra::default();
                slip_kiln::snippet::parse_with_tables(&snippet, &extra, |p| {
                    let path =
                        |f| p.path(f).map(|s: &str| s.as_bytes().to_vec()).unwrap_or_default();
                    let input = Input {
                        ast: p.ast,
                        sm: p.sm,
                        subject_path: &path,
                        inclusions: Some(p.inclusions()),
                    };
                    let plain =
                        records(&input, &RuleTable::empty(), ReadOnly::EVERY_FILE, &[], &[], &[])
                            .unwrap();
                    let key = plain
                        .iter()
                        .find(|r| r.name == existing_name)
                        .unwrap_or_else(|| panic!("missing {existing_name}"))
                        .id;
                    let own = if dep_h.is_some() {
                        Own::Listed(vec!["dep.h".to_owned()])
                    } else {
                        Own::All
                    };
                    with_own(&input, &own, |ro| {
                        let out = digest_under(&input, &rules, ro, &[key], &[]);
                        let d = common::digested(out);
                        let (indet, _) = hard(&d);
                        indet
                    })
                })
                .expect("snippet parses")
            })
            .unwrap()
            .join()
            .unwrap()
    };

    // (1) Unlisted `acme` -> 201 unnamed -> `target {}`: kills dropping `listed_cause`
    // in `stays_cause` (`acme`) and in `holds0_cause` (`r2_user::<using_directive modern>`).
    let table_both = RuleTable::new(vec![rule_acme.clone(), rule_modern]).unwrap();
    let src_1 = format!(
        "namespace other {{ int y() {{ return 1; }} }}\n\
         namespace acme {{\n{}\n}}\n\
         namespace modern {{ int m() {{ return 4; }} }}\n\
         namespace r2_user {{ using namespace modern; }}\n",
        make_deep("")
    );
    let indet_1 = run_deep(None, src_1, table_both, "other::y()");
    assert!(indet_1.contains("acme"), "1 (stays_cause): expected acme indeterminate: {indet_1:?}");
    assert!(
        indet_1.contains("r2_user::<using_directive modern>"),
        "1 (holds0_cause): expected r2_user directive indeterminate: {indet_1:?}"
    );
    assert!(
        !indet_1.contains("other")
            && !indet_1.contains("modern")
            && !indet_1.contains("modern::m()"),
        "1: unrelated units must stay clean: {indet_1:?}"
    );

    // (2) C-linkage decl inside 201-deep `target` sets `holds1_cause` via `n_cause`
    // (`ns_refs.rs:758`, killing fr2's K). A prior global `extern "C" void cf();`
    // ensures `representative(cf)` is outside the unnamed namespaces so
    // `in_c_linkage(cf)` is genuinely `true` and Pass 2 takes the C-linkage arm.
    let table_one = RuleTable::new(vec![rule_acme]).unwrap();
    let dep_2 = "namespace acme { struct Dep {}; }\n".to_owned();
    let src_2 = format!(
        "#include \"dep.h\"\n\
         extern \"C\" void cf();\n\
         namespace acme {{\n\
           int x() {{ return 1; }}\n\
           {}\n\
         }}\n",
        make_deep("extern \"C\" void cf();")
    );
    let indet_2 = run_deep(Some(dep_2), src_2, table_one.clone(), "acme::x()");
    assert!(
        indet_2.contains("legacy (the moved part of acme)"),
        "2 (C-linkage holds1_cause): expected mapped view unit indeterminate: {indet_2:?}"
    );
    assert!(
        !indet_2.contains("acme") && !indet_2.contains("acme::x()"),
        "2: acme and acme::x() must stay clean: {indet_2:?}"
    );

    // (3) Read-only 201-deep `target` (`owned == false`, so `own_view_cause == None`):
    // forward walk warms `u1..u201`, so `target` is indeterminate SOLELY via `i.listed_cause`
    // in `ns_refs.rs:828`.
    let dep_3 = make_deep("");
    let src_3 = "#include \"dep.h\"\n\
                 namespace other { int y() { return 1; } }\n\
                 namespace acme { int g() { return 2; } }\n"
        .to_owned();
    let indet_3 = run_deep(Some(dep_3), src_3, table_one.clone(), "other::y()");
    assert!(
        indet_3.iter().any(|n| n.ends_with("::target")),
        "3 (listed_cause -> probe_cause): expected ::target indeterminate: {indet_3:?}"
    );
    assert!(
        !indet_3.contains("acme") && !indet_3.contains("acme::g()"),
        "3: acme and acme::g() must stay clean: {indet_3:?}"
    );

    // (4) Listed `acme` enclosing 201 unnamed -> `target`: `p_listed` clears `direct_cause`,
    // so `acme` and its shallow members (`acme::ok()`) are NOT indeterminate (only the
    // entities nested past `DEPTH_LIMIT` carry `walk/depth` on their own keys, WP-208).
    let src_4 = format!(
        "namespace acme {{\nint ok() {{ return 1; }}\n{}\n}}\n",
        make_deep("int g() { return 1; }")
    );
    let indet_4 = run_deep(None, src_4, table_one, "acme");
    assert!(
        !indet_4.contains("acme") && !indet_4.contains("acme::ok()"),
        "4 (listed ancestor clears direct_cause): expected acme and acme::ok() clean, got: {indet_4:?}"
    );
}

/// WP-144 3rd-review S1 & N1: on `existing/probe-abort-r1-direct-member`,
/// `o`'s own key (via `query::Keys`) is clean in the unruled pre-image and
/// `Indeterminate` in the post-image solely because `route()`'s direct-member
/// arm calls `entity_view_res(x)` and merges `x`'s probe cause into
/// `route_cause` (also exercising `query::Keys`'s eager depth-0 `ns_table`
/// build for N1 when a non-namespace declaration is queried first).
#[test]
fn wp144_s1_route_direct_member_key_is_indeterminate() {
    use slip_kiln::kiln::ast::decl::DeclKind;
    use slip_kiln::kiln::ast::names::DeclNameView;

    let dir = common::manifest().join("tests/rules/existing/probe-abort-r1-direct-member");
    let pre = common::with_side(&dir, Side::A, |input| {
        let mut keys = slip_digest::query::Keys::new(input);
        let o = input
            .ast
            .decls
            .ids()
            .find(|&d| {
                let n = input.ast.decls.get(d);
                n.kind() == DeclKind::FunctionTemplate
                    && matches!(input.ast.names.view(n.name()), DeclNameView::Identifier(s) if input.ast.symbols().as_str(s) == "o")
            })
            .expect("o in pre-image");
        assert!(keys.key_id(o).is_ok(), "o's key in pre-image must be clean");
        records(input, &RuleTable::empty(), ReadOnly::EVERY_FILE, &[], &[], &[])
    })
    .unwrap()
    .unwrap();
    let lines = lines_of(&dir).unwrap();
    common::with_side(&dir, Side::B, |input| {
        let plain = records(input, &RuleTable::empty(), ReadOnly::EVERY_FILE, &[], &[], &[]).unwrap();
        let t = table(&lines, &pre, &plain).unwrap();
        let (existing, existing_local) = existing_of(&dir, &pre, &plain).unwrap();
        let ro_list = readonly_of(&dir).unwrap().expect("readonly.txt");
        with_own(input, &Own::Listed(ro_list), |ro| {
            let mut keys = slip_digest::query::Keys::with_rules(
                input,
                &t.table,
                ro,
                &existing,
                &existing_local,
                &[],
            );
            let o = input
                .ast
                .decls
                .ids()
                .find(|&d| {
                    let n = input.ast.decls.get(d);
                    n.kind() == DeclKind::FunctionTemplate
                        && matches!(input.ast.names.view(n.name()), DeclNameView::Identifier(s) if input.ast.symbols().as_str(s) == "o")
                })
                .expect("o in post-image");
            assert!(
                matches!(keys.key_id(o), Err(slip_digest::query::NoKey::Indeterminate(_))),
                "S1: o's key in post-image must be indeterminate via route() direct-member cause, got: {:?}",
                keys.key_id(o)
            );
        });
    })
    .unwrap();
}

const ENTRIES_CASES: &[&str] = &["places", "f1-rename-x"];
const ENTRIES: &[&str] = &[
    "places: made fresh::C rule 0 main.cpp:5:26",
    "places: made fresh::inner2::Z rule 0 main.cpp:5:69",
    "places: fixed old::f() T d.h:1:22",
    "places: fixed old::inner::Y T d.h:2:42",
    "f1-rename-x: made fresh::D2 rule 1 main.cpp:1:26",
    "f1-rename-x: made fresh::k rule 0 main.cpp:1:45",
];

/// WP-146 ruling 2, F1 & WP-208: on `tests/own_lists/deep-no-post` (205
/// namespaces deep, past `DEPTH_LIMIT = 200`), height-checked memos ensure
/// owned `X` deterministically fails closed with `Cause::Unaccounted("walk/depth")`
/// instead of receiving a memo-warmed determinate key with `post: None`.
/// (The defensive `Made { post: None }` emission when `post_key`'s `apart`
/// hits `DEPTH_LIMIT` on an already keyed entity is pinned directly by
/// `own_lists::tests::made_without_post_and_fixed_unkeyable_on_depth_abort`.)
#[test]
fn wp146_made_without_post() {
    let dir = common::manifest().join("tests/own_lists/deep-no-post");
    let pre = common::with_side(&dir, Side::A, |input| {
        records(input, &RuleTable::empty(), ReadOnly::EVERY_FILE, &[], &[], &[])
    })
    .unwrap()
    .unwrap();
    let lines = lines_of(&dir).unwrap();
    let out = common::with_side(&dir, Side::B, |input| {
        let plain =
            records(input, &RuleTable::empty(), ReadOnly::EVERY_FILE, &[], &[], &[]).unwrap();
        let t = table(&lines, &pre, &plain).unwrap();
        digest_with(input, &t.table, ReadOnly::NO_FILE, &[], &[], true, &[])
    })
    .unwrap();
    let x_causes: Vec<Cause> = out
        .causes
        .iter()
        .filter(|(k, _)| {
            out.names.iter().any(|(nk, n)| nk == k && n.rsplit("::").next() == Some("X"))
        })
        .map(|(_, c)| *c)
        .collect();
    assert_eq!(x_causes, [Cause::Unaccounted("walk/depth")], "{:?}", out.causes);
}

/// WP-150 stage 3, item 9 & WP-208: on `tests/own_lists/deep-no-post` (205
/// namespaces deep, past `DEPTH_LIMIT = 200`), height-checked memos ensure
/// `X` deterministically fails closed with `Cause::Unaccounted("walk/depth")`
/// instead of receiving a memo-warmed determinate key. (The `FixedAs::Unkeyable`
/// fallback emission when `as_if_owned` / `chain_produced` fails on an already
/// keyed entity is pinned by
/// `own_lists::tests::made_without_post_and_fixed_unkeyable_on_depth_abort`.)
#[test]
fn wp150_fixed_unkeyable() {
    let dir = common::manifest().join("tests/own_lists/deep-no-post");
    let pre = common::with_side(&dir, Side::A, |input| {
        records(input, &RuleTable::empty(), ReadOnly::EVERY_FILE, &[], &[], &[])
    })
    .unwrap()
    .unwrap();
    let lines = lines_of(&dir).unwrap();
    let out = common::with_side(&dir, Side::B, |input| {
        let plain =
            records(input, &RuleTable::empty(), ReadOnly::EVERY_FILE, &[], &[], &[]).unwrap();
        let t = table(&lines, &pre, &plain).unwrap();
        digest_with(input, &t.table, ReadOnly::EVERY_FILE, &[], &[], true, &[])
    })
    .unwrap();
    let x_causes: Vec<Cause> = out
        .causes
        .iter()
        .filter(|(k, _)| {
            out.names.iter().any(|(nk, n)| nk == k && n.rsplit("::").next() == Some("X"))
        })
        .map(|(_, c)| *c)
        .collect();
    assert_eq!(x_causes, [Cause::Unaccounted("walk/depth")], "{:?}", out.causes);
}

/// One row of [`wp146_joins`]: the keys stage 3's join reads, by shape.
enum Join {
    /// T: the made entry (case, name)'s `key` is the fixed T entry (case,
    /// name)'s key.
    T(&'static str, &'static str, &'static str, &'static str),
    /// M: the made entry's `post` is the fixed M entry's key.
    M(&'static str, &'static str, &'static str, &'static str),
    /// No join: no key of either case's made entries (`key` or `post`) is
    /// the key of a fixed entry of the other.
    No(&'static str, &'static str),
}

/// WP-146 ruling 2, F2: per shape, the keys the join of stage 3 reads
/// (`made.key == fixed.key` for T, `made.post == fixed.key` for M), over
/// the observers cases. A helper standing for the join, not stage 3.
#[test]
fn wp146_joins() {
    use std::collections::HashMap;
    let mut outs: HashMap<&str, Output> = HashMap::new();
    let mut get = |c: &'static str| -> Output {
        outs.entry(c).or_insert_with(|| observer(&observers_dir(c))).clone()
    };
    let mut problems = Vec::new();
    for row in JOINS {
        match *row {
            Join::T(x, made, y, fixed) | Join::M(x, made, y, fixed) => {
                let m_out = get(x);
                let f_out = get(y);
                let (want_as, label) = match row {
                    Join::T(..) => (slip_digest::FixedAs::T, "T"),
                    _ => (slip_digest::FixedAs::M, "M"),
                };
                let Some(m) = m_out.made.iter().find(|m| m.name == made) else {
                    problems.push(format!("{x}: no made {made}"));
                    continue;
                };
                let Some(f) = f_out.fixed.iter().find(|f| f.name == fixed && f.as_ == want_as)
                else {
                    problems.push(format!("{y}: no fixed {label} {fixed}"));
                    continue;
                };
                let joined = match want_as {
                    slip_digest::FixedAs::T => m.key == f.key,
                    slip_digest::FixedAs::M => m.post == Some(f.key),
                    slip_digest::FixedAs::Unkeyable => false,
                };
                if !joined {
                    problems
                        .push(format!("{x} made {made} and {y} fixed {label} {fixed}: no join"));
                }
            }
            Join::No(a, b) => {
                let (oa, ob) = (get(a), get(b));
                for (p, q, pn, qn) in [(&oa, &ob, a, b), (&ob, &oa, b, a)] {
                    for m in &p.made {
                        for f in &q.fixed {
                            if f.key == m.key || Some(f.key) == m.post {
                                problems.push(format!(
                                    "{pn} made {} and {qn} fixed {:?} {}: a join",
                                    m.name, f.as_, f.name
                                ));
                            }
                        }
                    }
                }
            }
        }
    }
    assert!(problems.is_empty(), "\n{}", problems.join("\n"));
}

const JOINS: &[Join] = &[
    Join::T("s1-u1", "fresh::hook(int)", "s1-u0", "old::hook(int)"),
    Join::T("s2-u1", "fresh::W", "s2-u0", "old::W"),
    Join::T("s3-u1", "fresh::level", "s3-u0", "old::level"),
    Join::T("s4-u1", "fresh::conv", "s4-u0", "old::conv"),
    Join::No("s5-u1", "s5-u0"),
    Join::T("s6-u1", "fresh::twice(int)", "s6-u0", "old::twice(int)"),
    Join::T("s6-u0-both", "fresh::twice(int)", "s6-u0-both", "old::twice(int)"),
    Join::T("s7-u1", "fresh::box", "s7-u0", "old::box"),
    Join::T("s7-u1", "fresh::box", "s7-h-u1", "old::box"),
    Join::No("s7-h-u1", "s7-h-u1"),
    Join::T("s8-u1", "fresh::peek(const old::D &)", "s8-u0", "old::peek(const old::D &)"),
    Join::No("s8-u1", "s8-u1"),
    Join::M("s9-u1", "fresh::g(int)", "s9-u0", "fresh::g(int)"),
    Join::M("s10-u1", "fresh::g(int)", "s10-u0", "fresh::g(int)"),
    Join::M("s10-own-key-u1", "fresh::g(int)", "s10-own-key-u0", "fresh::g(int)"),
    Join::No("s11-u0", "s11-u1"),
    Join::No("s11-u0", "s11-u0"),
    Join::No("s12-u2", "s1-u0"),
    Join::No("s12-u2", "s1-u1"),
    Join::No("s13-u0", "s13-u1"),
    Join::No("s13-u0", "s13-u0"),
    Join::No("s14-u1", "s14-u0"),
    Join::No("s15-u0", "s15-u0"),
    Join::No("s16-u0", "s16-u0"),
    // WP-180 closed S17 per observer: both direct-first and through-first now
    // mark fresh::UserData fixed M (and fail with Mismatch), so neither makes it.
    Join::No("s17-direct-first", "s17-direct-first"),
    Join::No("s17-direct-first", "s17-through-first"),
    Join::M("s18-own-macro", "fresh::Thing", "s18-dep-macro", "fresh::Thing"),
    Join::No("s19-u0", "s19-u1"),
    Join::No("s20-u0", "s20-u1"),
    Join::T("s21-u1", "fresh::id_t", "s21-u0", "old::id_t"),
    Join::T("s22-u1", "fresh::peek(old::D<int> &)", "s22-u0", "old::peek(old::D<int> &)"),
    Join::No("s22-u1", "s22-u1"),
    Join::T("s23-u1", "fresh::hook(int)", "s23-u0", "old::hook(int)"),
    Join::No("places", "places"),
    // Ruling 2, F1: a correct edit, renamed while moved onto a name a
    // dependency already has in the target (or moved to the root): two
    // entities before and after, no join.
    Join::No("f1-rename-x", "f1-rename-y"),
    Join::No("f1-root-x", "f1-root-y"),
];

/// The reader of `rules.txt` (`common/rules.rs`): every form, and the
/// errors of the text.
/// WP-110 (the re-check): `readonly.txt` refuses a line that would have
/// no effect, with a message; `main.cpp` and a header are accepted.
#[test]
fn readonly_txt_refuses_lines_with_no_effect() {
    let dir = scratch::Scratch::from_root(common::work_root, "rules-readonly-txt").unwrap();
    for (name, text) in [("a.cpp", ""), ("b.cpp", ""), ("dep.h", ""), ("rules.txt", "")] {
        std::fs::write(dir.join(name), text).unwrap();
    }
    let with = |lines: &str| {
        std::fs::write(dir.join("readonly.txt"), lines).unwrap();
        readonly_of(&dir)
    };
    assert_eq!(
        with("dep.h\nmain.cpp # both mains\n"),
        Ok(Some(vec!["dep.h".into(), "main.cpp".into()]))
    );
    for (line, says) in [
        ("b.cpp", "is parsed as `main.cpp`"),
        ("a.cpp", "is parsed as `main.cpp`"),
        ("t.cpp", "is parsed as `main.cpp`"),
        ("rules.txt", "is no file the case parses"),
        ("nothere.h", "is no file the case parses"),
    ] {
        let e = with(&format!("dep.h\n{line}\n")).unwrap_err();
        assert!(e.starts_with("readonly.txt:2: ") && e.contains(says), "{line}: {e}");
    }
    assert_eq!(with("# nothing\n"), Err("readonly.txt names no file".into()));
}

#[test]
fn rules_txt_forms() {
    use common::rules::{DiscRef, Entity, Image, NameRef, ParentRef};
    let ent =
        |k: Option<slip_model::keys::KeyKind>, t: &str| Entity { kind: k, text: t.to_owned() };
    let text = "# a comment\n\n  relocate acme => :: legacy\nrelocate [function] a::f(int) => b :: =\n\
                rule function | mapped b | id g | disc-of pre a::f(int) | pre a | name-of pre a::f(int)\n\
                rule class | root | name-of post (anonymous struct for Q) | none | c_linkage | id P\n";
    let got = read(text).expect("the text reads");
    assert_eq!(got.len(), 4);
    assert_eq!(
        got[0],
        (
            3,
            Line::Relocate { entity: ent(None, "acme"), parent: None, name: Some("legacy".into()) }
        )
    );
    assert_eq!(
        got[1],
        (
            4,
            Line::Relocate {
                entity: ent(Some(slip_model::keys::KeyKind::Function), "a::f(int)"),
                parent: Some(ent(None, "b")),
                name: None
            }
        )
    );
    assert_eq!(
        got[2].1,
        Line::Rule {
            kind: slip_model::keys::KeyKind::Function,
            parent: ParentRef::Mapped(ent(None, "b")),
            name: NameRef::Id("g".into()),
            disc: DiscRef::Of(Image::Pre, ent(None, "a::f(int)")),
            to_parent: ParentRef::Of(Image::Pre, ent(None, "a")),
            to_name: NameRef::Of(Image::Pre, ent(None, "a::f(int)")),
        }
    );
    assert_eq!(
        got[3].1,
        Line::Rule {
            kind: slip_model::keys::KeyKind::Class,
            parent: ParentRef::Root,
            name: NameRef::Of(Image::Post, ent(None, "(anonymous struct for Q)")),
            disc: DiscRef::None,
            to_parent: ParentRef::CLinkage,
            to_name: NameRef::Id("P".into()),
        }
    );
    for bad in [
        "move a => :: b",
        "relocate a :: b",
        "relocate a => b",
        "relocate a => :: 1b",
        "relocate [nokind] a => :: b",
        "relocate => :: b",
        "rule function | root | id f | none | root",
        "rule nokind | root | id f | none | root | id g",
        "rule function | elsewhere a | id f | none | root | id g",
        "rule function | root | id 1f | none | root | id g",
        "rule function | root | id f | some | root | id g",
    ] {
        assert!(read(bad).is_err(), "{bad}");
    }
}

/// WP-180 Decision 5 (`spec/verify.md` §2.1): an unmatched skipped inclusion
/// in a read-only chain (or transitive closure), an incomplete inclusion
/// record, or a missing inclusion record under per-file ownership makes
/// `<order>` indeterminate and answers read-only for every file (never owned
/// by default), with `made` and `fixed` agreeing with the walk.
///
/// Pair: under `ReadOnly::NO_FILE` (every file owned) the same unmatched
/// record has no effect and `made` holds the moved entity; under
/// `ReadOnly::EVERY_FILE` the digests equal the empty-table digests with no
/// indeterminate units.
#[test]
#[allow(clippy::too_many_lines, reason = "end-to-end check of every Decision 5 fail-closed case")]
fn skipped_unmatched_indeterminate() {
    use slip_digest::{FixedAs, digest};
    use slip_kiln::inclusions::InclusionOutcome;
    use slip_kiln::snippet::{Snippet, parse};
    use slip_model::keys::{Key, KeyKind, Name, Parent, Rule};

    let own_h = "#pragma once\nnamespace NS { struct Thing { int v; }; }\n";
    let dep_h = "#include \"own.h\"\nnamespace dep_ns { void keep(); }\n";
    let pre_src = "#define NS legacy\n#include \"own.h\"\n#include \"dep.h\"\nint u(legacy::Thing* p) { return p->v; }\n";
    let post_src = "#define NS acme\n#include \"own.h\"\n#include \"dep.h\"\nint u(acme::Thing* p) { return p->v; }\n";

    let rule = Rule {
        parent: Parent::Root,
        kind: KeyKind::Namespace,
        name: Name::Identifier(b"acme".to_vec()),
        disc: None,
        to_parent: Parent::Root,
        to_name: Name::Identifier(b"legacy".to_vec()),
    };
    let table = RuleTable::new(vec![rule]).expect("table");
    let ownership = Ownership {
        owned: vec![b"/case".to_vec()],
        readonly: vec![b"/case/dep.h".to_vec()],
        rebuilt: Vec::new(),
    };
    let order_key =
        Key { parent: Parent::Root, kind: KeyKind::Order, name: Name::Order, disc: None }.id();

    std::thread::Builder::new()
        .stack_size(slip_digest::STACK_SIZE)
        .spawn(move || {
            let order_unit = |out: &Output| {
                out.digests
                    .groups
                    .iter()
                    .flat_map(|g| g.units.iter().flatten())
                    .find(|u| u.key == order_key)
                    .copied()
                    .expect("<order> unit")
            };
            let order_cause = |out: &Output| -> Option<Cause> {
                out.causes.iter().find(|(k, _)| *k == order_key).map(|(_, c)| *c)
            };
            let empty_table = RuleTable::empty();
            let empty_opts = Options {
                rules: &empty_table,
                read_only: ReadOnly::EVERY_FILE,
                existing: &[],
                existing_local: &[],
                existing_openings: &[],
                detail: Detail::All,
                names: true,
                rule_use: false,
                reach_net: false,
                owned_lists: false,
            };
            let pre_files = [("main.cpp", pre_src), ("own.h", own_h), ("dep.h", dep_h)];
            let pre_snip =
                Snippet { files: &pre_files, main: "main.cpp", include: &[""], std: "c++20" };
            let pre_out = parse(&pre_snip, |p| {
                let subj = |f: slip_kiln::kiln::source::FileId| -> Vec<u8> {
                    let n = p.sm.file_name(f);
                    if n.starts_with('<') { Vec::new() } else { format!("/case/{n}").into_bytes() }
                };
                digest(
                    &Input {
                        ast: p.ast,
                        sm: p.sm,
                        subject_path: &subj,
                        inclusions: Some(p.inclusions()),
                    },
                    &empty_opts,
                )
            })
            .expect("pre parses");

            let post_files = [("main.cpp", post_src), ("own.h", own_h), ("dep.h", dep_h)];
            let post_snip =
                Snippet { files: &post_files, main: "main.cpp", include: &[""], std: "c++20" };
            parse(&post_snip, |p| {
                let post_subj = |f: slip_kiln::kiln::source::FileId| -> Vec<u8> {
                    let n = p.sm.file_name(f);
                    if n.starts_with('<') { Vec::new() } else { format!("/case/{n}").into_bytes() }
                };
                let post_empty = digest(
                    &Input {
                        ast: p.ast,
                        sm: p.sm,
                        subject_path: &post_subj,
                        inclusions: Some(p.inclusions()),
                    },
                    &empty_opts,
                );
                let ro_files = ReadOnlyFiles::new(Some(&ownership), p.sm, &post_subj);
                let run = |inclusions: Option<&slip_kiln::inclusions::Inclusions>,
                           ro: ReadOnly<'_>| {
                    let opts = Options {
                        rules: &table,
                        read_only: ro,
                        existing: &[],
                        existing_local: &[],
                        existing_openings: &[],
                        detail: Detail::All,
                        names: true,
                        rule_use: true,
                        reach_net: false,
                        owned_lists: false,
                    };
                    digest(
                        &Input { ast: p.ast, sm: p.sm, subject_path: &post_subj, inclusions },
                        &opts,
                    )
                };

                // 1. Control pair (matched): <order> is determinate, Thing is fixed M (read-only).
                let matched = run(Some(p.inclusions()), ReadOnly::files(&ro_files));
                assert_eq!(order_unit(&matched).flags & 1, 0, "matched skipped row is determinate");
                assert!(
                    matched.made.is_empty(),
                    "matched: Thing must not be made: {:?}",
                    matched.made
                );
                assert!(
                    matched.fixed.iter().any(|f| f.as_ == FixedAs::M && f.name == "acme::Thing"),
                    "matched: Thing must be fixed M: {:?}",
                    matched.fixed
                );
                assert_ne!(matched.digests, pre_out.digests);

                // 2. Unmatched skipped row (`file: None`): <order> indeterminate, Thing fixed M.
                let mut unmatched_none = p.inclusions().clone();
                let mut cleared = 0usize;
                for row in &mut unmatched_none.rows {
                    if row.outcome == InclusionOutcome::SkippedOnce {
                        row.file = None;
                        cleared += 1;
                    }
                }
                assert_eq!(cleared, 1, "expected exactly one SkippedOnce row");
                let out_none = run(Some(&unmatched_none), ReadOnly::files(&ro_files));
                assert_ne!(
                    order_unit(&out_none).flags & 1,
                    0,
                    "unmatched (None) must taint <order>"
                );
                assert_eq!(
                    order_cause(&out_none),
                    Some(Cause::Unaccounted("owned/unmatched-skipped-inclusion"))
                );
                assert!(out_none.made.is_empty(), "unmatched (None): must never default to owned");
                assert!(
                    out_none.fixed.iter().any(|f| f.as_ == FixedAs::M && f.name == "acme::Thing"),
                    "unmatched (None): Thing must be fixed M: {:?}",
                    out_none.fixed
                );

                // 3. Pair under ReadOnly::NO_FILE (every file owned): equal to pre, determinate.
                let owned_pair = run(Some(&unmatched_none), ReadOnly::NO_FILE);
                assert_eq!(order_unit(&owned_pair).flags & 1, 0, "NO_FILE stays determinate");
                assert_eq!(owned_pair.digests, pre_out.digests, "NO_FILE pair equals pre");
                assert!(
                    owned_pair.made.iter().any(|m| m.name == "acme::Thing"),
                    "NO_FILE pair: Thing is made: {:?}",
                    owned_pair.made
                );
                assert!(owned_pair.fixed.is_empty(), "NO_FILE pair: fixed must be empty");

                // 4. Under ReadOnly::EVERY_FILE: equals empty-table digests, determinate.
                let every_pair = run(Some(&unmatched_none), ReadOnly::EVERY_FILE);
                assert_eq!(order_unit(&every_pair).flags & 1, 0, "EVERY_FILE stays determinate");
                assert_eq!(every_pair.digests, post_empty.digests, "EVERY_FILE equals empty table");

                // 5. Unmatched skipped row pointing at a FileId that was never entered.
                let unentered = p.sm.add_virtual("ghost.h", String::new()).expect("virtual buffer");
                let mut unmatched_fid = p.inclusions().clone();
                for row in &mut unmatched_fid.rows {
                    if row.outcome == InclusionOutcome::SkippedOnce {
                        row.file = Some(unentered);
                    }
                }
                let out_fid = run(Some(&unmatched_fid), ReadOnly::files(&ro_files));
                assert_ne!(
                    order_unit(&out_fid).flags & 1,
                    0,
                    "unentered FileId must taint <order>"
                );
                assert_eq!(
                    order_cause(&out_fid),
                    Some(Cause::Unaccounted("owned/unmatched-skipped-inclusion"))
                );
                assert!(out_fid.made.is_empty(), "unentered FileId: must never default to owned");
                assert!(
                    out_fid.fixed.iter().any(|f| f.as_ == FixedAs::M && f.name == "acme::Thing"),
                    "unentered FileId: Thing must be fixed M"
                );

                // 6. Incomplete inclusion record (`inc.incomplete = true`): fail closed.
                let mut incomplete = p.inclusions().clone();
                incomplete.incomplete = true;
                let out_inc = run(Some(&incomplete), ReadOnly::files(&ro_files));
                assert_ne!(
                    order_unit(&out_inc).flags & 1,
                    0,
                    "incomplete record must taint <order>"
                );
                assert_eq!(
                    order_cause(&out_inc),
                    Some(Cause::Unaccounted("owned/incomplete-inclusions"))
                );
                assert!(out_inc.made.is_empty(), "incomplete record: must never default to owned");

                // 7. Missing inclusion record (`inclusions: None`): fail closed.
                let out_missing = run(None, ReadOnly::files(&ro_files));
                assert_ne!(
                    order_unit(&out_missing).flags & 1,
                    0,
                    "missing record must taint <order>"
                );
                assert_eq!(
                    order_cause(&out_missing),
                    Some(Cause::Unaccounted("owned/no-inclusions"))
                );
                assert!(out_missing.made.is_empty(), "missing record: must never default to owned");
            })
            .expect("post parses");

            // 8. Unmatched row reached via transitive closure (Decision 2 + Decision 5):
            //    dep.h -> x.h (matched), x.h -> y.h (file: None).
            let y_h = "#pragma once\nnamespace acme { struct Deep { int v; }; }\n";
            let x_h = "#pragma once\n#include \"y.h\"\n";
            let dep_x = "#include \"x.h\"\n";
            let tr_src =
                "#include \"x.h\"\n#include \"dep.h\"\nint u(acme::Deep* p) { return p->v; }\n";
            let tr_files = [("main.cpp", tr_src), ("y.h", y_h), ("x.h", x_h), ("dep.h", dep_x)];
            let tr_snip =
                Snippet { files: &tr_files, main: "main.cpp", include: &[""], std: "c++20" };
            parse(&tr_snip, |p| {
                let tr_subj = |f: slip_kiln::kiln::source::FileId| -> Vec<u8> {
                    let n = p.sm.file_name(f);
                    if n.starts_with('<') { Vec::new() } else { format!("/case/{n}").into_bytes() }
                };
                let tr_ro = ReadOnlyFiles::new(Some(&ownership), p.sm, &tr_subj);
                let mut tr_inc = p.inclusions().clone();
                let mut cleared_y = 0usize;
                for row in &mut tr_inc.rows {
                    if row.written.as_ref() == "\"y.h\"" {
                        row.file = None;
                        cleared_y += 1;
                    }
                }
                assert_eq!(cleared_y, 1);
                let tr_opts = Options {
                    rules: &table,
                    read_only: ReadOnly::files(&tr_ro),
                    existing: &[],
                    existing_local: &[],
                    existing_openings: &[],
                    detail: Detail::All,
                    names: true,
                    rule_use: true,
                    reach_net: false,
                    owned_lists: false,
                };
                let tr_out = digest(
                    &Input {
                        ast: p.ast,
                        sm: p.sm,
                        subject_path: &tr_subj,
                        inclusions: Some(&tr_inc),
                    },
                    &tr_opts,
                );
                assert_ne!(
                    order_unit(&tr_out).flags & 1,
                    0,
                    "unmatched transitive row must taint <order>"
                );
                assert_eq!(
                    order_cause(&tr_out),
                    Some(Cause::Unaccounted("owned/unmatched-skipped-inclusion"))
                );
                assert!(
                    tr_out.made.is_empty(),
                    "unmatched transitive row: must never default to owned"
                );
            })
            .expect("transitive parses");
        })
        .unwrap()
        .join()
        .unwrap();
}

/// WP-180 STOP check 1 (real disk): verifies that Kiln's skipped inclusion
/// rows match the entered `FileId` even when the read-only file includes the
/// owned header through a symlink or through a different path spelling
/// (`../sub/../own/own.h`). No hard links are created.
#[test]
#[allow(clippy::too_many_lines, reason = "real-disk fixture for symlink and dotdot path spellings")]
fn wp180_symlink_and_path_spelling_match() {
    use slip_digest::FixedAs;
    use slip_kiln::inclusions::InclusionOutcome;
    use slip_kiln::{ParseOptions, parse_observer_with};
    use slip_model::hash::content_digest;
    use slip_model::keys::{Key, KeyKind, Name, Parent, Rule};
    use slip_model::{Command, FileRef, Language, Observer, Phase};

    let root = scratch::Scratch::from_root(common::work_root, "wp180-symlink-spelling").unwrap();
    std::fs::create_dir_all(root.join("own")).unwrap();
    std::fs::create_dir_all(root.join("dep")).unwrap();
    std::fs::create_dir_all(root.join("sub")).unwrap();
    std::fs::create_dir_all(root.join("alias")).unwrap();

    std::fs::write(
        root.join("own/own.h"),
        "#pragma once\nnamespace acme { struct SymType { int v; }; }\n",
    )
    .unwrap();
    std::os::unix::fs::symlink("../own/own.h", root.join("alias/sym_own.h")).unwrap();
    std::fs::write(root.join("dep/dep_sym.h"), "#include \"../alias/sym_own.h\"\n").unwrap();
    std::fs::write(root.join("dep/dep_dotdot.h"), "#include \"../sub/../own/own.h\"\n").unwrap();

    let real_root = std::fs::canonicalize(&root).unwrap();
    let rule = Rule {
        parent: Parent::Root,
        kind: KeyKind::Namespace,
        name: Name::Identifier(b"acme".to_vec()),
        disc: None,
        to_parent: Parent::Root,
        to_name: Name::Identifier(b"legacy".to_vec()),
    };
    let table = RuleTable::new(vec![rule]).expect("table");
    let ownership = Ownership {
        owned: vec![real_root.as_os_str().as_encoded_bytes().to_vec()],
        readonly: vec![real_root.join("dep").as_os_str().as_encoded_bytes().to_vec()],
        rebuilt: Vec::new(),
    };
    let order_key =
        Key { parent: Parent::Root, kind: KeyKind::Order, name: Name::Order, disc: None }.id();

    for (case, dep_hdr) in [("symlink", "dep/dep_sym.h"), ("dotdot", "dep/dep_dotdot.h")] {
        let main_path = root.join(format!("main_{case}.cpp"));
        let src = format!(
            "#include \"own/own.h\"\n#include \"{dep_hdr}\"\nint u(acme::SymType* p) {{ return p->v; }}\n"
        );
        std::fs::write(&main_path, &src).unwrap();
        let real_main = std::fs::canonicalize(&main_path).unwrap();
        let real_main_bytes = real_main.as_os_str().as_encoded_bytes().to_vec();
        let command = Command {
            directory: real_root.as_os_str().as_encoded_bytes().to_vec(),
            argv: vec![
                b"clang++".to_vec(),
                b"-std=c++20".to_vec(),
                b"-c".to_vec(),
                real_main_bytes.clone(),
            ],
            env: Vec::new(),
        };
        let obs = Observer {
            id: command.observer_id(),
            command,
            language: Language::Cxx,
            main: FileRef {
                path: real_main_bytes,
                size: src.len() as u64,
                content: content_digest(src.as_bytes()),
            },
            cost_hint: src.len() as u64,
            origins: Vec::new(),
        };
        let mut p_opts = ParseOptions::default();
        p_opts.pp_record = true;
        let (_shard, res) = parse_observer_with(&obs, Phase::Verify, 1, p_opts, |unit| {
            let inc = unit.inclusions().expect("pp_record enabled");
            let skipped_count = inc
                .rows
                .iter()
                .filter(|r| r.outcome == InclusionOutcome::SkippedOnce && r.file.is_some())
                .count();
            assert_eq!(
                skipped_count, 1,
                "{case}: expected 1 matched SkippedOnce row: {:?}",
                inc.rows
            );
            let subject = |p: &[u8]| p.to_vec();
            let subj_id = |f: slip_kiln::kiln::source::FileId| {
                unit.real_path(f).map_or_else(Vec::new, <[u8]>::to_vec)
            };
            let ro = ReadOnlyFiles::new(Some(&ownership), unit.sm(), &subj_id);
            let d_opts = Options {
                rules: &table,
                read_only: ReadOnly::files(&ro),
                existing: &[],
                existing_local: &[],
                existing_openings: &[],
                detail: Detail::All,
                names: true,
                rule_use: true,
                reach_net: false,
                owned_lists: false,
            };
            slip_digest::map::digest_unit(unit, &d_opts, &subject).expect("digest")
        })
        .expect("parse");
        let out = res.expect("ok parse");
        let ord = out
            .digests
            .groups
            .iter()
            .flat_map(|g| g.units.iter().flatten())
            .find(|u| u.key == order_key)
            .copied()
            .expect("<order>");
        assert_eq!(
            ord.flags & 1,
            0,
            "{case}: Kiln matched symlink/spelling so <order> must be determinate; causes={:?}",
            out.causes
        );
        assert!(out.made.is_empty(), "{case}: SymType must be read-only (not made)");
        assert!(
            out.fixed.iter().any(|f| f.as_ == FixedAs::M && f.name == "acme::SymType"),
            "{case}: SymType must be fixed M: {:?}",
            out.fixed
        );
    }
}

/// WP-180 FR1 W1 (interim fail-closed): a tainted file whose entered instance
/// has any skipped conditional group makes `<order>` indeterminate with cause
/// `ownership/skipped-group-in-tainted-file` and records the opener's
/// `file:line`.
#[test]
fn wp180_w1_skipped_group_in_tainted_file_cause_and_opener() {
    use slip_kiln::snippet::{Snippet, parse};
    use slip_model::keys::{Key, KeyKind, Name, Parent, Rule};

    let rule = Rule {
        parent: Parent::Root,
        kind: KeyKind::Namespace,
        name: Name::Identifier(b"acme".to_vec()),
        disc: None,
        to_parent: Parent::Root,
        to_name: Name::Identifier(b"legacy".to_vec()),
    };
    let table = RuleTable::new(vec![rule]).expect("table");
    let ownership = Ownership {
        owned: vec![b"/case".to_vec()],
        readonly: vec![b"/case/dep.h".to_vec()],
        rebuilt: Vec::new(),
    };
    let order_key =
        Key { parent: Parent::Root, kind: KeyKind::Order, name: Name::Order, disc: None }.id();

    let x_h = "#pragma once\n#if DEP_WANTS_Y\n#include \"y.h\"\n#endif\n";
    let y_h = "#pragma once\nnamespace acme { struct CondY { int v; }; }\n";
    let dep_h = "#define DEP_WANTS_Y 1\n#include \"x.h\"\n";
    let main_cpp = "#include \"x.h\"\n#include \"y.h\"\n#include \"dep.h\"\nint u(acme::CondY* p) { return p->v; }\n";
    std::thread::Builder::new()
        .stack_size(slip_digest::STACK_SIZE)
        .spawn(move || {
            let files = [("main.cpp", main_cpp), ("x.h", x_h), ("y.h", y_h), ("dep.h", dep_h)];
            let snip = Snippet { files: &files, main: "main.cpp", include: &[""], std: "c++20" };
            parse(&snip, |p| {
                let subj = |f: slip_kiln::kiln::source::FileId| -> Vec<u8> {
                    let n = p.sm.file_name(f);
                    if n.starts_with('<') { Vec::new() } else { format!("/case/{n}").into_bytes() }
                };
                let ro = ReadOnlyFiles::new(Some(&ownership), p.sm, &subj);
                let opts = Options {
                    rules: &table,
                    read_only: ReadOnly::files(&ro),
                    existing: &[],
                    existing_local: &[],
                    existing_openings: &[],
                    detail: Detail::All,
                    names: true,
                    rule_use: true,
                    reach_net: false,
                    owned_lists: false,
                };
                let out = slip_digest::digest(
                    &Input {
                        ast: p.ast,
                        sm: p.sm,
                        subject_path: &subj,
                        inclusions: Some(p.inclusions()),
                    },
                    &opts,
                );
                let cause = out.causes.iter().find(|(k, _)| *k == order_key).map(|(_, c)| *c);
                assert_eq!(
                    cause,
                    Some(Cause::Unsupported("ownership/skipped-group-in-tainted-file")),
                    "W1 must taint <order> with skipped-group-in-tainted-file; causes={:?}",
                    out.causes
                );
                assert_eq!(
                    out.skipped_group_opener,
                    Some((b"/case/x.h".to_vec(), 2, 1)),
                    "W1 must record file:line of the skipped group's opener"
                );
            })
            .expect("snippet parses");
        })
        .unwrap()
        .join()
        .unwrap();
}

/// WP-180 FR1 M1 (`zz_p13`): an `Entered` inclusion whose body was read does
/// not seed a file-wide taint; owned `funcs.def` included in `dep_ns` by
/// read-only `dep.h` and in `acme` by `main.cpp` stays `made` in both orders.
#[test]
fn wp180_m1_zz_p13_xmacro_both_orders() {
    use slip_kiln::snippet::{Snippet, parse};
    use slip_model::keys::{Key, KeyKind, Name, Parent, Rule};

    let rule = Rule {
        parent: Parent::Root,
        kind: KeyKind::Namespace,
        name: Name::Identifier(b"acme".to_vec()),
        disc: None,
        to_parent: Parent::Root,
        to_name: Name::Identifier(b"legacy".to_vec()),
    };
    let table = RuleTable::new(vec![rule]).expect("table");
    let ownership = Ownership {
        owned: vec![b"/case".to_vec()],
        readonly: vec![b"/case/dep.h".to_vec()],
        rebuilt: Vec::new(),
    };
    let order_key =
        Key { parent: Parent::Root, kind: KeyKind::Order, name: Name::Order, disc: None }.id();

    let funcs_def = "void inc_fn();\n";
    let dep_h = "namespace dep_ns {\n#include \"funcs.def\"\n}\n";
    let cases = [
        (
            "dep-first",
            "#include \"dep.h\"\nnamespace acme {\n#include \"funcs.def\"\n}\nvoid u() { dep_ns::inc_fn(); acme::inc_fn(); }\n",
        ),
        (
            "owned-first",
            "namespace acme {\n#include \"funcs.def\"\n}\n#include \"dep.h\"\nvoid u() { dep_ns::inc_fn(); acme::inc_fn(); }\n",
        ),
    ];

    std::thread::Builder::new()
        .stack_size(slip_digest::STACK_SIZE)
        .spawn(move || {
            for (label, main_cpp) in cases {
                let files = [("main.cpp", main_cpp), ("funcs.def", funcs_def), ("dep.h", dep_h)];
                let snip =
                    Snippet { files: &files, main: "main.cpp", include: &[""], std: "c++20" };
                parse(&snip, |p| {
                    let subj = |f: slip_kiln::kiln::source::FileId| -> Vec<u8> {
                        let n = p.sm.file_name(f);
                        if n.starts_with('<') {
                            Vec::new()
                        } else {
                            format!("/case/{n}").into_bytes()
                        }
                    };
                    let ro = ReadOnlyFiles::new(Some(&ownership), p.sm, &subj);
                    let opts = Options {
                        rules: &table,
                        read_only: ReadOnly::files(&ro),
                        existing: &[],
                        existing_local: &[],
                        existing_openings: &[],
                        detail: Detail::All,
                        names: true,
                        rule_use: true,
                        reach_net: false,
                        owned_lists: false,
                    };
                    let out = slip_digest::digest(
                        &Input {
                            ast: p.ast,
                            sm: p.sm,
                            subject_path: &subj,
                            inclusions: Some(p.inclusions()),
                        },
                        &opts,
                    );
                    assert!(
                        !out.causes.iter().any(|(k, _)| *k == order_key),
                        "{label}: <order> must be determinate: {:?}",
                        out.causes
                    );
                    assert!(
                        out.made.iter().any(|m| m.name == "acme::inc_fn()"),
                        "{label}: acme::inc_fn() must be made: {:?}",
                        out.made
                    );
                    assert!(
                        out.fixed.is_empty(),
                        "{label}: fixed must be empty (dep_ns::inc_fn is untouched): {:?}",
                        out.fixed
                    );
                })
                .expect("snippet parses");
            }
        })
        .unwrap()
        .join()
        .unwrap();
}

/// WP-180 FR1 S2: `Fixed.through` names the read-only dependency cutter for
/// skip-tainted files — direct skip, transitive 2+ levels (`zz_p03`), and
/// through an owned intermediate (`m11`).
#[test]
fn wp180_s2_fixed_through_skip_tainted() {
    let want = |name: &str, file: &str, through: &str| {
        vec![(name.to_owned(), file.to_owned(), through.to_owned())]
    };

    // 1. Direct skip: main.cpp enters own/h.h, then dep/r1.h skips own/h.h.
    assert_eq!(
        fixed_through_entries(
            &[
                ("own/h.h", "#pragma once\nnamespace fresh { int f(int); }\n"),
                ("dep/r1.h", "#include \"../own/h.h\"\n"),
                ("main.cpp", "#include \"own/h.h\"\n#include \"dep/r1.h\"\nint a = fresh::f(1);\n"),
            ],
            &["dep"],
        ),
        want("fresh::f(int)", "own/h.h", "dep/r1.h"),
    );

    // 2. Transitive 2+ levels deep (zz_p03): dep/r1.h skips own/l1.h -> own/l2.h -> own/l3.h.
    assert_eq!(
        fixed_through_entries(
            &[
                ("own/l3.h", "#pragma once\nnamespace fresh { int deep(int); }\n"),
                ("own/l2.h", "#pragma once\n#include \"l3.h\"\n"),
                ("own/l1.h", "#pragma once\n#include \"l2.h\"\n"),
                ("dep/r1.h", "#include \"../own/l1.h\"\n"),
                (
                    "main.cpp",
                    "#include \"own/l1.h\"\n#include \"dep/r1.h\"\nint a = fresh::deep(1);\n",
                ),
            ],
            &["dep"],
        ),
        want("fresh::deep(int)", "own/l3.h", "dep/r1.h"),
    );

    // 3. Through an owned intermediate (m11): dep/r1.h -> own/mid.h -> skipped own/h.h.
    assert_eq!(
        fixed_through_entries(
            &[
                ("own/h.h", "#pragma once\nnamespace fresh { int via_mid(int); }\n"),
                ("own/mid.h", "#include \"h.h\"\n"),
                ("dep/r1.h", "#include \"../own/mid.h\"\n"),
                (
                    "main.cpp",
                    "#include \"own/h.h\"\n#include \"dep/r1.h\"\nint a = fresh::via_mid(1);\n",
                ),
            ],
            &["dep"],
        ),
        want("fresh::via_mid(int)", "own/h.h", "dep/r1.h"),
    );
}

/// Shared helper for WP-180 FR2 snippet tests with `relocate legacy => :: acme`
/// and `readonly = ["/case/dep.h"]` (or custom readonly paths under `/case/`).
fn wp180_snippet_digest(files: &[(&str, &str)], readonly: &[&str]) -> (Output, slip_model::Digest) {
    use slip_kiln::snippet::{Extra, Snippet, parse_with_tables};
    use slip_model::keys::{Key, KeyKind, Name, Parent, Rule};

    let rule = Rule {
        parent: Parent::Root,
        kind: KeyKind::Namespace,
        name: Name::Identifier(b"acme".to_vec()),
        disc: None,
        to_parent: Parent::Root,
        to_name: Name::Identifier(b"legacy".to_vec()),
    };
    let table = RuleTable::new(vec![rule]).expect("table");
    let ownership = Ownership {
        owned: vec![b"/case".to_vec()],
        readonly: readonly.iter().map(|p| format!("/case/{p}").into_bytes()).collect(),
        rebuilt: Vec::new(),
    };
    let order_key =
        Key { parent: Parent::Root, kind: KeyKind::Order, name: Name::Order, disc: None }.id();
    let owned_files: Vec<(String, String)> =
        files.iter().map(|(k, v)| ((*k).to_owned(), (*v).to_owned())).collect();
    let out = std::thread::Builder::new()
        .stack_size(slip_digest::STACK_SIZE)
        .spawn(move || {
            let pairs: Vec<(&str, &str)> =
                owned_files.iter().map(|(k, v)| (k.as_str(), v.as_str())).collect();
            let snip = Snippet { files: &pairs, main: "main.cpp", include: &[""], std: "c++20" };
            parse_with_tables(&snip, &Extra::default(), |p| {
                assert_eq!(p.errors, 0, "{}", p.diagnostics);
                let subj = |f: slip_kiln::kiln::source::FileId| -> Vec<u8> {
                    let n = p.sm.file_name(f);
                    if n.starts_with('<') { Vec::new() } else { format!("/case/{n}").into_bytes() }
                };
                let ro = ReadOnlyFiles::new(Some(&ownership), p.sm, &subj);
                let opts = Options {
                    rules: &table,
                    read_only: ReadOnly::files(&ro),
                    existing: &[],
                    existing_local: &[],
                    existing_openings: &[],
                    detail: Detail::All,
                    names: true,
                    rule_use: true,
                    reach_net: false,
                    owned_lists: false,
                };
                slip_digest::digest(
                    &Input {
                        ast: p.ast,
                        sm: p.sm,
                        subject_path: &subj,
                        inclusions: Some(p.inclusions()),
                    },
                    &opts,
                )
            })
            .expect("snippet parses")
        })
        .unwrap()
        .join()
        .unwrap();
    (out, order_key)
}

/// WP-180 FR2 WA1 (`q01b`), WA1 earlier-branch (`#ifdef ... #else`), WA2
/// (`q01`), WA3 (`q12`), plus negative control (`#ifdef _WIN32` in read-only):
/// verifies the distinct cause `ownership/skipped-group-reads-owned-macro` and
/// opener `(file, line, col)`.
#[test]
fn wp180_fr2_wa1_wa2_wa3_cause_and_opener() {
    let want_cause = Some(Cause::Unsupported("ownership/skipped-group-reads-owned-macro"));

    // WA1 (q01b): external Lakos guard in read-only dep.h reading Y_H from owned y.h.
    let (out, order_key) = wp180_snippet_digest(
        &[
            (
                "y.h",
                "#ifndef Y_H\n#define Y_H\nnamespace acme { struct CondY { int v; }; }\n#endif\n",
            ),
            (
                "dep.h",
                "#ifndef Y_H\n#include \"y.h\"\n#endif\nnamespace dep_ns { void take(int); }\n",
            ),
            (
                "main.cpp",
                "#include \"y.h\"\n#include \"dep.h\"\nint u(acme::CondY* p) { return p->v; }\n",
            ),
        ],
        &["dep.h"],
    );
    assert_eq!(out.causes.iter().find(|(k, _)| *k == order_key).map(|(_, c)| *c), want_cause);
    assert_eq!(out.skipped_group_opener, Some((b"/case/dep.h".to_vec(), 1, 1)));

    // WA1 earlier-branch: `#ifdef Y_H` is taken, `#else` is skipped because the
    // earlier branch read `Y_H` defined in owned `y.h` (kills dropping earlier-branch walk).
    let (out, order_key) = wp180_snippet_digest(
        &[
            (
                "y.h",
                "#ifndef Y_H\n#define Y_H\nnamespace acme { struct CondY { int v; }; }\n#endif\n",
            ),
            (
                "dep.h",
                "#ifdef Y_H\nnamespace dep_ns { void take(int); }\n#else\n#include \"y.h\"\n#endif\n",
            ),
            (
                "main.cpp",
                "#include \"y.h\"\n#include \"dep.h\"\nint u(acme::CondY* p) { return p->v; }\n",
            ),
        ],
        &["dep.h"],
    );
    assert_eq!(out.causes.iter().find(|(k, _)| *k == order_key).map(|(_, c)| *c), want_cause);
    assert_eq!(out.skipped_group_opener, Some((b"/case/dep.h".to_vec(), 3, 1)));

    // WA2 (q01): dispatch header with no declarations on a read-only chain.
    let (out, order_key) = wp180_snippet_digest(
        &[
            (
                "y.h",
                "#ifndef Y_H\n#define Y_H\nnamespace acme { struct CondY { int v; }; }\n#endif\n",
            ),
            ("x.h", "#if DEP_WANTS_Y && !defined(Y_H)\n#include \"y.h\"\n#endif\n"),
            ("dep.h", "#define DEP_WANTS_Y 1\n#include \"x.h\"\n"),
            (
                "main.cpp",
                "#include \"x.h\"\n#include \"y.h\"\n#include \"dep.h\"\nint u(acme::CondY* p) { return p->v; }\n",
            ),
        ],
        &["dep.h"],
    );
    assert_eq!(out.causes.iter().find(|(k, _)| *k == order_key).map(|(_, c)| *c), want_cause);
    assert_eq!(out.skipped_group_opener, Some((b"/case/x.h".to_vec(), 1, 1)));

    // WA3 (q12): foreign guard macro defined in main.cpp plus non-MI tail in own.h.
    let (out, order_key) = wp180_snippet_digest(
        &[
            (
                "own.h",
                "#ifndef OWN_DONE\nnamespace acme { struct T { int v; }; }\n#endif\nnamespace xns { int own_tail(); }\n",
            ),
            ("dep.h", "#include \"own.h\"\n"),
            (
                "main.cpp",
                "#include \"own.h\"\n#define OWN_DONE 1\n#include \"dep.h\"\nint u(acme::T* p) { return p->v + xns::own_tail(); }\n",
            ),
        ],
        &["dep.h"],
    );
    assert_eq!(out.causes.iter().find(|(k, _)| *k == order_key).map(|(_, c)| *c), want_cause);
    assert_eq!(out.skipped_group_opener, Some((b"/case/own.h".to_vec(), 1, 1)));

    // Control: `#ifdef _WIN32` in read-only dep.h reads no owned macro -> determinate.
    let (out, order_key) = wp180_snippet_digest(
        &[
            (
                "dep.h",
                "#ifdef _WIN32\n#include \"missing.h\"\n#endif\nnamespace dep_ns { void take(int); }\n",
            ),
            (
                "main.cpp",
                "#include \"dep.h\"\nnamespace acme { struct Ok { int v; }; }\nint u(acme::Ok* p) { return p->v; }\n",
            ),
        ],
        &["dep.h"],
    );
    assert_eq!(out.causes.iter().find(|(k, _)| *k == order_key), None, "{:?}", out.causes);
    assert!(out.made.iter().any(|m| m.name == "acme::Ok"), "{:?}", out.made);
}

/// WP-180 FR2 `n9`: the W1 check (`ownership/skipped-group-in-tainted-file`)
/// excludes ONLY `skipped_by_own_macro` instances, never an entered instance
/// whose skipped group did not read an earlier instance of itself (even if that
/// instance has zero declarations, zero `#define`s, and zero child inclusions).
#[test]
fn wp180_fr2_n9_tainted_no_decl_instance_not_excluded() {
    let (out, order_key) = wp180_snippet_digest(
        &[
            // Instance 0 (from main.cpp, before `FLAG` is defined): `#if FLAG` is
            // skipped, zero decls, zero `#define`s, zero child includes, NOT
            // `skipped_by_own_macro`. Instance 1 (from main.cpp with `FLAG=1`)
            // defines `X_DONE`. Instance 2 (from read-only `dep.h`) is skipped
            // by `X_DONE` (`skipped_by_own_macro` -> taints `x.h`).
            // Instance 0 MUST trigger W1 (`skipped-group-in-tainted-file`).
            ("extra.h", "\n"),
            (
                "x.h",
                "#if FLAG && !defined(X_DONE)\n#define X_DONE 1\n#include \"extra.h\"\nnamespace acme { struct S { int v; }; }\n#endif\n",
            ),
            ("dep.h", "#include \"x.h\"\n"),
            (
                "main.cpp",
                "#include \"x.h\"\n#define FLAG 1\n#include \"x.h\"\n#include \"dep.h\"\nint u(acme::S* p) { return p->v; }\n",
            ),
        ],
        &["dep.h"],
    );
    assert_eq!(
        out.causes.iter().find(|(k, _)| *k == order_key).map(|(_, c)| *c),
        Some(Cause::Unsupported("ownership/skipped-group-in-tainted-file")),
        "n9: non-skipped_by_own_macro instance must trigger W1; causes={:?}",
        out.causes
    );
    assert_eq!(out.skipped_group_opener, Some((b"/case/x.h".to_vec(), 1, 1)));
}

/// WP-180 FR2 SF1 (`E3`, kills `n1`): when the main file itself is tainted by
/// a skipped read-only inclusion and contains a skipped conditional group, W1
/// checks `inc.main_file` and marks `<order>` indeterminate.
#[test]
fn wp180_fr2_sf1_e3_tainted_main_file() {
    let (out, order_key) = wp180_snippet_digest(
        &[
            ("dep.h", "#include \"main.cpp\"\n"),
            (
                "main.cpp",
                "#ifndef MAIN_H\n#define MAIN_H\n#include \"dep.h\"\n#if 0\n#include \"never.h\"\n#endif\nnamespace acme { struct M { int v; }; }\nint u(acme::M* p) { return p->v; }\n#endif\n",
            ),
        ],
        &["dep.h"],
    );
    assert_eq!(
        out.causes.iter().find(|(k, _)| *k == order_key).map(|(_, c)| *c),
        Some(Cause::Unsupported("ownership/skipped-group-in-tainted-file")),
        "E3: tainted main file with skipped group must trigger W1; causes={:?}",
        out.causes
    );
    assert_eq!(out.skipped_group_opener, Some((b"/case/main.cpp".to_vec(), 4, 1)));
}

/// Shared helper for WP-180 FR2 real-disk observer tests (`dep/` read-only,
/// rule `relocate legacy => :: acme`).
fn wp180_disk_digest(
    root: &Path,
    main_rel: &str,
    extra_argv: &[&[u8]],
    check_inc: impl FnOnce(&slip_kiln::inclusions::Inclusions) + Send,
) -> (Output, slip_model::Digest) {
    wp180_disk_digest_edited(root, main_rel, extra_argv, |inc, _| check_inc(inc))
}

/// As [`wp180_disk_digest`]; `None` when the front end failed the unit.
fn wp180_disk_try(
    root: &Path,
    main_rel: &str,
    extra_argv: &[&[u8]],
    check_inc: impl FnOnce(&slip_kiln::inclusions::Inclusions) + Send,
) -> (Option<Output>, slip_model::Digest) {
    wp180_disk_try_edited(root, main_rel, extra_argv, |inc, _| check_inc(inc))
}

/// [`wp180_disk_digest`] over a copy of the unit's inclusion table that
/// `edit` may change first: a seam for record shapes no fixture makes.
fn wp180_disk_digest_edited(
    root: &Path,
    main_rel: &str,
    extra_argv: &[&[u8]],
    edit: impl FnOnce(&mut slip_kiln::inclusions::Inclusions, &slip_kiln::kiln::source::SourceManager)
    + Send,
) -> (Output, slip_model::Digest) {
    let (out, order_key) = wp180_disk_try_edited(root, main_rel, extra_argv, edit);
    (out.expect("ok parse"), order_key)
}

/// As [`wp180_disk_digest_edited`]; `None` when the front end failed the unit.
fn wp180_disk_try_edited(
    root: &Path,
    main_rel: &str,
    extra_argv: &[&[u8]],
    edit: impl FnOnce(&mut slip_kiln::inclusions::Inclusions, &slip_kiln::kiln::source::SourceManager)
    + Send,
) -> (Option<Output>, slip_model::Digest) {
    let (_shard, out, order_key) = wp180_disk_shard_edited(root, main_rel, extra_argv, &[], edit);
    (out, order_key)
}

/// As [`wp180_disk_try_edited`], with the parse's shard (its outcome says
/// why a unit failed).
fn wp180_disk_shard_edited(
    root: &Path,
    main_rel: &str,
    extra_argv: &[&[u8]],
    rebuilt: &[&str],
    edit: impl FnOnce(&mut slip_kiln::inclusions::Inclusions, &slip_kiln::kiln::source::SourceManager)
    + Send,
) -> (slip_model::Shard, Option<Output>, slip_model::Digest) {
    use slip_kiln::{ParseOptions, parse_observer_with};
    use slip_model::hash::content_digest;
    use slip_model::keys::{Key, KeyKind, Name, Parent, Rule};
    use slip_model::{Command, FileRef, Language, Observer, Phase};

    let real_root = std::fs::canonicalize(root).unwrap();
    let main_path = root.join(main_rel);
    let main_src = std::fs::read_to_string(&main_path).unwrap();
    let real_main = std::fs::canonicalize(&main_path).unwrap();
    let real_main_bytes = real_main.as_os_str().as_encoded_bytes().to_vec();
    let rule = Rule {
        parent: Parent::Root,
        kind: KeyKind::Namespace,
        name: Name::Identifier(b"acme".to_vec()),
        disc: None,
        to_parent: Parent::Root,
        to_name: Name::Identifier(b"legacy".to_vec()),
    };
    let table = RuleTable::new(vec![rule]).expect("table");
    let ownership = Ownership {
        owned: vec![real_root.as_os_str().as_encoded_bytes().to_vec()],
        readonly: vec![real_root.join("dep").as_os_str().as_encoded_bytes().to_vec()],
        rebuilt: rebuilt
            .iter()
            .map(|p| real_root.join(p).as_os_str().as_encoded_bytes().to_vec())
            .collect(),
    };
    let mut argv = vec![b"clang++".to_vec(), b"-std=c++20".to_vec()];
    argv.extend(extra_argv.iter().map(|a| (*a).to_vec()));
    argv.push(b"-c".to_vec());
    argv.push(real_main_bytes.clone());
    let command = Command {
        directory: real_root.as_os_str().as_encoded_bytes().to_vec(),
        argv,
        env: Vec::new(),
    };
    let obs = Observer {
        id: command.observer_id(),
        command,
        language: Language::Cxx,
        main: FileRef {
            path: real_main_bytes,
            size: main_src.len() as u64,
            content: content_digest(main_src.as_bytes()),
        },
        cost_hint: main_src.len() as u64,
        origins: Vec::new(),
    };
    let mut p_opts = ParseOptions::default();
    p_opts.resolve_skipped_includes = true;
    p_opts.written = true;
    let (shard, res) = parse_observer_with(&obs, Phase::Verify, 1, p_opts, |unit| {
        let mut inc = unit.inclusions().expect("pp_record enabled").clone();
        edit(&mut inc, unit.sm());
        let subject = |p: &[u8]| p.to_vec();
        let subj_id = |f: slip_kiln::kiln::source::FileId| {
            unit.ownership_path(f).map_or_else(Vec::new, <[u8]>::to_vec)
        };
        let ro = ReadOnlyFiles::new(Some(&ownership), unit.sm(), &subj_id);
        let d_opts = Options {
            rules: &table,
            read_only: ReadOnly::files(&ro),
            existing: &[],
            existing_local: &[],
            existing_openings: &[],
            detail: Detail::All,
            names: true,
            rule_use: true,
            reach_net: false,
            owned_lists: false,
        };
        slip_digest::map::with_input(unit, &subject, |input| {
            slip_digest::digest(&Input { inclusions: Some(&inc), ..*input }, &d_opts)
        })
        .expect("digest")
    })
    .expect("parse");
    let order_key =
        Key { parent: Parent::Root, kind: KeyKind::Order, name: Name::Order, disc: None }.id();
    (shard, res, order_key)
}

/// WP-180 FR2 MF2 (probe D): a header-unit `import "../own/own.h";` inside
/// read-only `dep/dep.h` produces an `Entered` row with `is_header_import`,
/// which MUST seed like `Imported` so `acme::T` is pinned to `fixed M` (never
/// `made`). Also verifies a skipped conditional group inside the imported
/// header unit triggers W1 (`ownership/skipped-group-in-tainted-file`).
#[test]
fn wp180_fr2_mf2_header_unit_import_probe_d() {
    use slip_digest::FixedAs;
    use slip_kiln::inclusions::InclusionOutcome;

    let root = scratch::Scratch::from_root(common::work_root, "wp180-mf2-probe-d").unwrap();
    std::fs::create_dir_all(root.join("own")).unwrap();
    std::fs::create_dir_all(root.join("dep")).unwrap();
    std::fs::write(
        root.join("own/own.h"),
        "#pragma once\nnamespace acme { struct T { int v; }; }\n",
    )
    .unwrap();
    std::fs::write(root.join("dep/dep.h"), "import \"../own/own.h\";\n").unwrap();
    std::fs::write(
        root.join("main.cpp"),
        "#include \"own/own.h\"\n#include \"dep/dep.h\"\nint use(acme::T* p) { return p->v; }\n",
    )
    .unwrap();

    let (out, _) = wp180_disk_digest(&root, "main.cpp", &[], |inc| {
        assert!(
            inc.rows.iter().any(|r| {
                r.is_header_import && matches!(r.outcome, InclusionOutcome::Entered { .. })
            }),
            "probe D must exercise an Entered HeaderImport row: {:?}",
            inc.rows
        );
    });
    assert!(out.made.is_empty(), "probe D: acme::T must NOT be made: {:?}", out.made);
    assert!(
        out.fixed.iter().any(|f| f.as_ == FixedAs::M && f.name == "acme::T"),
        "probe D: acme::T must be fixed M: {:?}",
        out.fixed
    );

    // Second part: a skipped group inside a header unit imported from read-only
    // dep/dep_cond.h MUST be seen (not dropped) and trigger W1.
    std::fs::write(
        root.join("own/own_cond.h"),
        "#pragma once\n#if 0\n#include \"never.h\"\n#endif\nnamespace acme { struct T2 { int v; }; }\n",
    )
    .unwrap();
    std::fs::write(root.join("dep/dep_cond.h"), "import \"../own/own_cond.h\";\n").unwrap();
    std::fs::write(
        root.join("main_cond.cpp"),
        "#include \"own/own_cond.h\"\n#include \"dep/dep_cond.h\"\nint use(acme::T2* p) { return p->v; }\n",
    )
    .unwrap();
    let (out_cond, order_key) = wp180_disk_digest(&root, "main_cond.cpp", &[], |_| {});
    assert!(
        out_cond.fixed.iter().any(|f| f.as_ == FixedAs::M && f.name == "acme::T2"),
        "header unit with skipped group must still fix acme::T2: {:?}",
        out_cond.fixed
    );
    let own_cond_real = std::fs::canonicalize(root.join("own/own_cond.h"))
        .unwrap()
        .as_os_str()
        .as_encoded_bytes()
        .to_vec();
    assert_eq!(out_cond.skipped_group_opener, Some((own_cond_real, 2, 1)));
    assert!(out_cond.causes.iter().any(|(k, _)| *k == order_key));
}

/// WP-180 FR2 MF2: `IncContext::Imported` skipped conditionals carried in
/// `Inclusions::imported_skipped_conds` are never silently dropped:
/// - imported non-read-only file from a read-only import site triggers W1;
/// - imported read-only file reading an owned macro triggers WA1;
/// - imported read-only file reading no owned macro stays determinate.
#[test]
fn wp180_fr2_mf2_imported_context_skipped_conds() {
    use slip_kiln::inclusions::ImportedSkippedCond;
    use slip_kiln::snippet::{Extra, Snippet, parse_with_tables};
    use slip_model::keys::{Key, KeyKind, Name, Parent, Rule};

    let table = RuleTable::new(vec![Rule {
        parent: Parent::Root,
        kind: KeyKind::Namespace,
        name: Name::Identifier(b"acme".to_vec()),
        disc: None,
        to_parent: Parent::Root,
        to_name: Name::Identifier(b"legacy".to_vec()),
    }])
    .expect("table");
    let ownership = Ownership {
        owned: vec![b"/case".to_vec()],
        readonly: vec![b"/case/dep.h".to_vec(), b"/case/dep_sub.h".to_vec()],
        rebuilt: Vec::new(),
    };
    let order_key =
        Key { parent: Parent::Root, kind: KeyKind::Order, name: Name::Order, disc: None }.id();

    std::thread::Builder::new()
        .stack_size(slip_digest::STACK_SIZE)
        .spawn(move || {
            let files = [
                ("own.h", "namespace acme { struct S { int v; }; }\n"),
                ("dep_sub.h", "namespace dep_sub { int k(); }\n"),
                ("dep.h", "#include \"dep_sub.h\"\nnamespace dep_ns { int d(); }\n"),
                (
                    "main.cpp",
                    "#include \"own.h\"\n#include \"dep.h\"\nint u(acme::S* p) { return p->v; }\n",
                ),
            ];
            let snip = Snippet { files: &files, main: "main.cpp", include: &[""], std: "c++20" };
            parse_with_tables(&snip, &Extra::default(), |p| {
                let subj = |f: slip_kiln::kiln::source::FileId| -> Vec<u8> {
                    let n = p.sm.file_name(f);
                    if n.starts_with('<') { Vec::new() } else { format!("/case/{n}").into_bytes() }
                };
                let find =
                    |want: &str| p.sm.file_ids().find(|&f| p.sm.file_name(f) == want).unwrap();
                let (own_file, dep_file, sub_file) =
                    (find("own.h"), find("dep.h"), find("dep_sub.h"));
                let import_at = p.sm.loc(dep_file, 0);
                let run = |hash, file, read_def_files| {
                    let mut inc = p.inclusions().clone();
                    inc.imported_skipped_conds.push(ImportedSkippedCond {
                        hash,
                        cond: slip_kiln::inclusions::NO_COND,
                        file,
                        import_at,
                        read_def_files,
                        has_skipped_inc: true,
                    });
                    let ro = ReadOnlyFiles::new(Some(&ownership), p.sm, &subj);
                    let opts = Options {
                        rules: &table,
                        read_only: ReadOnly::files(&ro),
                        existing: &[],
                        existing_local: &[],
                        existing_openings: &[],
                        detail: Detail::All,
                        names: true,
                        rule_use: true,
                        reach_net: false,
                        owned_lists: false,
                    };
                    slip_digest::digest(
                        &Input {
                            ast: p.ast,
                            sm: p.sm,
                            subject_path: &subj,
                            inclusions: Some(&inc),
                        },
                        &opts,
                    )
                };
                let cause =
                    |o: &Output| o.causes.iter().find(|(k, _)| *k == order_key).map(|(_, c)| *c);

                // Case A: imported non-read-only file on read-only import site -> W1.
                let out_a = run(p.sm.loc(own_file, 0), Some(own_file), Vec::new());
                assert_eq!(
                    cause(&out_a),
                    Some(Cause::Unsupported("ownership/skipped-group-in-tainted-file"))
                );
                assert_eq!(out_a.skipped_group_opener, Some((b"/case/own.h".to_vec(), 1, 1)));

                // Case B: imported read-only file reading owned macro -> WA1.
                let out_b = run(p.sm.loc(sub_file, 0), Some(sub_file), vec![own_file]);
                assert_eq!(
                    cause(&out_b),
                    Some(Cause::Unsupported("ownership/skipped-group-reads-owned-macro"))
                );
                assert_eq!(out_b.skipped_group_opener, Some((b"/case/dep_sub.h".to_vec(), 1, 1)));

                // Case C (control): imported read-only file reading no owned macro -> determinate.
                let out_c = run(p.sm.loc(sub_file, 0), Some(sub_file), Vec::new());
                assert_eq!(cause(&out_c), None);
            })
            .expect("snippet parses");
        })
        .unwrap()
        .join()
        .unwrap();
}

/// WP-180 FR2 W1 probe matrix from review B (`q02`, `q03`, `q04`, `q05`,
/// `q06`, `q07`, `q07b`, `q08`).
#[test]
fn wp180_fr2_w1_probes_q02_to_q08() {
    let w1 = Some(Cause::Unsupported("ownership/skipped-group-in-tainted-file"));
    let y_h = "#pragma once\nnamespace acme { struct Y { int v; }; }\n";
    let main_xy = "#include \"x.h\"\n#include \"y.h\"\n#include \"dep.h\"\nint u(acme::Y* p) { return p->v; }\n";
    let assert_w1 = |label: &str, files: &[(&str, &str)]| {
        let (out, ok) = wp180_snippet_digest(files, &["dep.h"]);
        assert_eq!(out.causes.iter().find(|(k, _)| *k == ok).map(|(_, c)| *c), w1, "{label}");
    };

    // q02: skipped #else arm in tainted file.
    assert_w1(
        "q02",
        &[
            ("y.h", y_h),
            ("x.h", "#pragma once\n#if 1\nint x_ok();\n#else\n#include \"y.h\"\n#endif\n"),
            ("dep.h", "#include \"x.h\"\n"),
            (
                "main.cpp",
                "#include \"x.h\"\n#include \"y.h\"\n#include \"dep.h\"\nint u(acme::Y* p) { return p->v + x_ok(); }\n",
            ),
        ],
    );
    // q03: #ifndef of another file's guard in tainted file.
    assert_w1(
        "q03",
        &[
            ("y.h", "#ifndef Y_H\n#define Y_H\nnamespace acme { struct Y { int v; }; }\n#endif\n"),
            ("x.h", "#pragma once\n#ifndef Y_H\n#include \"y.h\"\n#endif\n"),
            ("dep.h", "#include \"x.h\"\n"),
            (
                "main.cpp",
                "#include \"y.h\"\n#include \"x.h\"\n#include \"dep.h\"\nint u(acme::Y* p) { return p->v; }\n",
            ),
        ],
    );
    // q04: skipped group only in l3.h, two hops past the seed.
    assert_w1(
        "q04",
        &[
            ("y.h", y_h),
            ("l3.h", "#pragma once\n#if DEP_Y\n#include \"y.h\"\n#endif\n"),
            ("l2.h", "#pragma once\n#include \"l3.h\"\n"),
            ("l1.h", "#pragma once\n#include \"l2.h\"\n"),
            ("dep.h", "#define DEP_Y 1\n#include \"l1.h\"\n"),
            (
                "main.cpp",
                "#include \"l1.h\"\n#include \"y.h\"\n#include \"dep.h\"\nint u(acme::Y* p) { return p->v; }\n",
            ),
        ],
    );
    // q05: __has_include condition in tainted file.
    assert_w1(
        "q05",
        &[
            ("y.h", y_h),
            ("x.h", "#pragma once\n#if __has_include(\"no_such.h\")\n#include \"y.h\"\n#endif\n"),
            ("dep.h", "#include \"x.h\"\n"),
            ("main.cpp", main_xy),
        ],
    );
    // q06: #include MACRO inside skipped group in tainted file.
    assert_w1(
        "q06",
        &[
            ("y.h", y_h),
            ("x.h", "#pragma once\n#ifdef INC_HDR\n#include INC_HDR\n#endif\n"),
            ("dep.h", "#define INC_HDR \"y.h\"\n#include \"x.h\"\n"),
            ("main.cpp", main_xy),
        ],
    );
    // q07 & q07b: #pragma once + guard / guard only in tainted file.
    for (label, x_h) in [
        (
            "q07",
            "#pragma once\n#ifndef X_H\n#define X_H\n#if DEP_Y\n#include \"y.h\"\n#endif\n#endif\n",
        ),
        ("q07b", "#ifndef X_H\n#define X_H\n#if DEP_Y\n#include \"y.h\"\n#endif\n#endif\n"),
    ] {
        assert_w1(
            label,
            &[
                ("y.h", y_h),
                ("x.h", x_h),
                ("dep.h", "#define DEP_Y 1\n#include \"x.h\"\n"),
                ("main.cpp", main_xy),
            ],
        );
    }
    // q08: tainted only through a skipped row of a tainted file.
    assert_w1(
        "q08",
        &[
            ("y.h", y_h),
            ("b.h", "#pragma once\n#if DEP_Y\n#include \"y.h\"\n#endif\n"),
            ("a.h", "#pragma once\n#include \"b.h\"\n"),
            ("dep.h", "#define DEP_Y 1\n#include \"a.h\"\n"),
            (
                "main.cpp",
                "#include \"b.h\"\n#include \"a.h\"\n#include \"y.h\"\n#include \"dep.h\"\nint u(acme::Y* p) { return p->v; }\n",
            ),
        ],
    );
}

/// WP-180 FR2 M1 (`q10`, `q11`), N1 (`q14`), and real-disk `E1`/`E2`
/// (`-include` + `#include_next` inside skipped group) probes from review B.
#[test]
fn wp180_fr2_m1_q14_and_e1_e2_probes() {
    use slip_digest::FixedAs;

    let w1 = Some(Cause::Unsupported("ownership/skipped-group-in-tainted-file"));
    let dep_def = "#define DECL(n) int dep_##n();\nnamespace dep_ns {\n#include \"items.def\"\n}\n#undef DECL\n";

    // q10: .def included twice in owned code with different DECL -> made both, determinate.
    let (out, ok) = wp180_snippet_digest(
        &[
            ("items.def", "DECL(f1)\n"),
            ("dep.h", dep_def),
            (
                "main.cpp",
                "#include \"dep.h\"\n#define DECL(n) void a_##n();\nnamespace acme {\n#include \"items.def\"\n}\n#undef DECL\n#define DECL(n) void b_##n();\nnamespace acme {\n#include \"items.def\"\n}\n#undef DECL\nvoid u() { acme::a_f1(); acme::b_f1(); }\n",
            ),
        ],
        &["dep.h"],
    );
    assert_eq!(out.causes.iter().find(|(k, _)| *k == ok), None, "q10: {:?}", out.causes);
    assert!(out.made.iter().any(|m| m.name == "acme::a_f1()"), "q10: {:?}", out.made);
    assert!(out.made.iter().any(|m| m.name == "acme::b_f1()"), "q10: {:?}", out.made);

    // q11: .def owned first, then read-only -> made, determinate.
    let (out, ok) = wp180_snippet_digest(
        &[
            ("items.def", "DECL(f1)\n"),
            ("dep.h", dep_def),
            (
                "main.cpp",
                "#define DECL(n) void a_##n();\nnamespace acme {\n#include \"items.def\"\n}\n#undef DECL\n#include \"dep.h\"\nvoid u() { acme::a_f1(); }\n",
            ),
        ],
        &["dep.h"],
    );
    assert_eq!(out.causes.iter().find(|(k, _)| *k == ok), None, "q11: {:?}", out.causes);
    assert!(out.made.iter().any(|m| m.name == "acme::a_f1()"), "q11: {:?}", out.made);

    // q14 (N1): classic `#ifndef G / #define G / ... / #else / #endif` non-MI form.
    // With Kiln WP-3728 narrowing, an empty `#else` (no inclusion directive) is
    // determinate while `acme::Classic` stays `fixed M`; an `#else` holding an
    // `#include` still triggers W1 (`skipped-group-in-tainted-file`).
    let (out, ok) = wp180_snippet_digest(
        &[
            (
                "own.h",
                "#ifndef OWN_G\n#define OWN_G\nnamespace acme { struct Classic { int v; }; }\n#else\n#endif\n",
            ),
            ("dep.h", "#include \"own.h\"\n"),
            (
                "main.cpp",
                "#include \"own.h\"\n#include \"dep.h\"\nint u(acme::Classic* p) { return p->v; }\n",
            ),
        ],
        &["dep.h"],
    );
    assert!(out.fixed.iter().any(|f| f.as_ == FixedAs::M && f.name == "acme::Classic"), "q14");
    assert_eq!(out.causes.iter().find(|(k, _)| *k == ok).map(|(_, c)| *c), None, "q14 narrowed");

    let (out, ok) = wp180_snippet_digest(
        &[
            ("extra.h", "\n"),
            (
                "own.h",
                "#ifndef OWN_G\n#define OWN_G\nnamespace acme { struct Classic { int v; }; }\n#else\n#include \"extra.h\"\n#endif\n",
            ),
            ("dep.h", "#include \"own.h\"\n"),
            (
                "main.cpp",
                "#include \"own.h\"\n#include \"dep.h\"\nint u(acme::Classic* p) { return p->v; }\n",
            ),
        ],
        &["dep.h"],
    );
    assert!(out.fixed.iter().any(|f| f.as_ == FixedAs::M && f.name == "acme::Classic"), "q14 inc");
    assert_eq!(out.causes.iter().find(|(k, _)| *k == ok).map(|(_, c)| *c), w1, "q14 inc");

    // E1 (-include) & E2 (#include_next in skipped group) on real disk.
    let root = scratch::Scratch::from_root(common::work_root, "wp180-e1-e2").unwrap();
    std::fs::create_dir_all(root.join("inc1")).unwrap();
    std::fs::create_dir_all(root.join("inc2")).unwrap();
    std::fs::create_dir_all(root.join("dep")).unwrap();
    std::fs::write(
        root.join("inc1/x.h"),
        "#pragma once\n#if DEP_Y\n#include_next \"y.h\"\n#endif\n",
    )
    .unwrap();
    std::fs::write(
        root.join("inc2/y.h"),
        "#pragma once\nnamespace acme { struct Y { int v; }; }\n",
    )
    .unwrap();
    std::fs::write(root.join("dep/dep.h"), "#define DEP_Y 1\n#include \"x.h\"\n").unwrap();
    std::fs::write(
        root.join("main.cpp"),
        "#include \"y.h\"\n#include \"dep/dep.h\"\nint u(acme::Y* p) { return p->v; }\n",
    )
    .unwrap();
    let (out, ok) = wp180_disk_digest(
        &root,
        "main.cpp",
        &[b"-Iinc1", b"-Iinc2", b"-include", b"inc1/x.h"],
        |_| {},
    );
    assert_eq!(out.causes.iter().find(|(k, _)| *k == ok).map(|(_, c)| *c), w1, "E1+E2");
}

/// WP-180 FR2 adversarial sweep — Axis 1 (another file / transitive nesting):
/// - V1a: owned macro in transitive owned header controlling skipped group in
///   transitive read-only header -> WA1 with opener in inner RO header.
/// - V1b: control — RO macro in transitive RO header controlling skipped group
///   in another RO header -> determinate, `acme::Ok` made.
/// - V1c: transitive owned intermediate on RO chain (`dep -> mid1 -> mid2`)
///   reading owned macro -> WA1 with opener in `mid2.h`.
/// - V1d: `-include own/pre.h` defining owned macro read by RO `dep/dep.h` -> WA1.
#[test]
fn wp180_sweep_axis1_transitive_files() {
    let wa1 = Some(Cause::Unsupported("ownership/skipped-group-reads-owned-macro"));
    let cause = |o: &Output, ok| o.causes.iter().find(|(k, _)| *k == ok).map(|(_, c)| *c);

    // V1a: main.cpp -> own_outer.h -> own_inner.h (#define DEEP_OWN_M 1);
    // dep_outer.h (RO) -> dep_inner.h (RO) skips #else reading DEEP_OWN_M.
    let (out, ok) = wp180_snippet_digest(
        &[
            ("y.h", "#pragma once\nnamespace acme { struct Y { int v; }; }\n"),
            ("own_inner.h", "#pragma once\n#define DEEP_OWN_M 1\n"),
            ("own_outer.h", "#pragma once\n#include \"own_inner.h\"\n"),
            (
                "dep_inner.h",
                "#pragma once\n#ifdef DEEP_OWN_M\nnamespace dep_ns { int ok(); }\n#else\n#include \"y.h\"\n#endif\n",
            ),
            ("dep_outer.h", "#pragma once\n#include \"dep_inner.h\"\n"),
            (
                "main.cpp",
                "#include \"own_outer.h\"\n#include \"y.h\"\n#include \"dep_outer.h\"\nint u(acme::Y* p) { return p->v; }\n",
            ),
        ],
        &["dep_outer.h", "dep_inner.h"],
    );
    assert_eq!(cause(&out, ok), wa1, "V1a: {:?}", out.causes);
    assert_eq!(out.skipped_group_opener, Some((b"/case/dep_inner.h".to_vec(), 4, 1)), "V1a opener");

    // V1b (control): RO macro in transitive RO header controlling skipped group
    // in another RO header -> determinate, acme::Ok made.
    let (out, ok) = wp180_snippet_digest(
        &[
            ("dep_cfg_inner.h", "#pragma once\n#define DEP_DEEP_M 1\n"),
            ("dep_cfg_outer.h", "#pragma once\n#include \"dep_cfg_inner.h\"\n"),
            (
                "dep_use.h",
                "#pragma once\n#ifdef DEP_DEEP_M\nnamespace dep_ns { int ok(); }\n#else\n#include \"never.h\"\n#endif\n",
            ),
            (
                "main.cpp",
                "#include \"dep_cfg_outer.h\"\n#include \"dep_use.h\"\nnamespace acme { struct Ok { int v; }; }\nint u(acme::Ok* p) { return p->v + dep_ns::ok(); }\n",
            ),
        ],
        &["dep_cfg_inner.h", "dep_cfg_outer.h", "dep_use.h"],
    );
    assert_eq!(cause(&out, ok), None, "V1b control: {:?}", out.causes);
    assert!(out.made.iter().any(|m| m.name == "acme::Ok"), "V1b made: {:?}", out.made);

    // V1c: transitive owned intermediate on RO chain (dep.h -> mid1.h -> mid2.h)
    // where mid2.h skips #ifndef Y_H reading owned y.h's macro.
    let (out, ok) = wp180_snippet_digest(
        &[
            ("y.h", "#ifndef Y_H\n#define Y_H\nnamespace acme { struct Y { int v; }; }\n#endif\n"),
            ("mid2.h", "#ifndef Y_H\n#include \"y.h\"\n#endif\n"),
            ("mid1.h", "#include \"mid2.h\"\n"),
            ("dep.h", "#include \"mid1.h\"\n"),
            (
                "main.cpp",
                "#include \"y.h\"\n#include \"dep.h\"\nint u(acme::Y* p) { return p->v; }\n",
            ),
        ],
        &["dep.h"],
    );
    assert_eq!(cause(&out, ok), wa1, "V1c: {:?}", out.causes);
    assert_eq!(out.skipped_group_opener, Some((b"/case/mid2.h".to_vec(), 1, 1)), "V1c opener");

    // V1d: `-include own/pre.h` defining owned macro read by RO `dep/dep.h`.
    let root = scratch::Scratch::from_root(common::work_root, "wp180-sweep-v1d").unwrap();
    std::fs::create_dir_all(root.join("own")).unwrap();
    std::fs::create_dir_all(root.join("dep")).unwrap();
    std::fs::write(root.join("own/pre.h"), "#define PRE_OWN 1\n").unwrap();
    std::fs::write(root.join("own/y.h"), "#pragma once\nnamespace acme { struct Y { int v; }; }\n")
        .unwrap();
    std::fs::write(
        root.join("dep/dep.h"),
        "#ifndef PRE_OWN\n#include \"../own/y.h\"\n#endif\nnamespace dep_ns { int ok(); }\n",
    )
    .unwrap();
    std::fs::write(
        root.join("main.cpp"),
        "#include \"own/y.h\"\n#include \"dep/dep.h\"\nint u(acme::Y* p) { return p->v; }\n",
    )
    .unwrap();
    let (out, ok) = wp180_disk_digest(&root, "main.cpp", &[b"-include", b"own/pre.h"], |_| {});
    assert_eq!(cause(&out, ok), wa1, "V1d: {:?}", out.causes);
    let dep_real = std::fs::canonicalize(root.join("dep/dep.h"))
        .unwrap()
        .as_os_str()
        .as_encoded_bytes()
        .to_vec();
    assert_eq!(out.skipped_group_opener, Some((dep_real, 1, 1)), "V1d opener");
}

/// WP-180 FR2 adversarial sweep — Axis 2 (macro expansion):
/// - V2a: function-like owned macro in RO `#if`.
/// - V2b/V2c: indirect macros (`DEP_M -> OWN_M` and `OWN_M -> DEP_M`).
/// - V2d: `#undef` / `pop_macro` of RO or command-line macro in owned file
///   plus negative controls (owned-only define+undef, RO undef, undef after).
/// - V2e: `#elif` chains (earlier taken owned, earlier false owned, unevaluated
///   `#elif OWN_M` control, earlier RO false + `#elif OWN_ZERO`).
#[test]
#[allow(clippy::too_many_lines, reason = "comprehensive Axis 2 macro-expansion variant matrix")]
fn wp180_sweep_axis2_macro_expansion() {
    let wa1 = Some(Cause::Unsupported("ownership/skipped-group-reads-owned-macro"));
    let cause = |o: &Output, ok| o.causes.iter().find(|(k, _)| *k == ok).map(|(_, c)| *c);
    let y_h = "#pragma once\nnamespace acme { struct Y { int v; }; }\n";

    // V2a: function-like owned macro.
    let (out, ok) = wp180_snippet_digest(
        &[
            ("y.h", y_h),
            ("dep.h", "#if OWN_FN(1)\n#include \"y.h\"\n#endif\nnamespace dep_ns { int ok(); }\n"),
            (
                "main.cpp",
                "#define OWN_FN(x) ((x) == 0)\n#include \"y.h\"\n#include \"dep.h\"\nint u(acme::Y* p) { return p->v; }\n",
            ),
        ],
        &["dep.h"],
    );
    assert_eq!(cause(&out, ok), wa1, "V2a function-like: {:?}", out.causes);
    assert_eq!(out.skipped_group_opener, Some((b"/case/dep.h".to_vec(), 1, 1)), "V2a opener");

    // V2b: indirect macro DEP_M -> OWN_M.
    let (out, ok) = wp180_snippet_digest(
        &[
            ("y.h", y_h),
            (
                "dep.h",
                "#define DEP_M OWN_M\n#if DEP_M\n#include \"y.h\"\n#endif\nnamespace dep_ns { int ok(); }\n",
            ),
            (
                "main.cpp",
                "#define OWN_M 0\n#include \"y.h\"\n#include \"dep.h\"\nint u(acme::Y* p) { return p->v; }\n",
            ),
        ],
        &["dep.h"],
    );
    assert_eq!(cause(&out, ok), wa1, "V2b DEP_M->OWN_M: {:?}", out.causes);
    assert_eq!(out.skipped_group_opener, Some((b"/case/dep.h".to_vec(), 2, 1)), "V2b opener");

    // V2c: indirect macro OWN_M -> DEP_M.
    let (out, ok) = wp180_snippet_digest(
        &[
            ("y.h", y_h),
            ("dep_cfg.h", "#define DEP_M 0\n"),
            ("dep.h", "#if OWN_M\n#include \"y.h\"\n#endif\nnamespace dep_ns { int ok(); }\n"),
            (
                "main.cpp",
                "#include \"dep_cfg.h\"\n#define OWN_M DEP_M\n#include \"y.h\"\n#include \"dep.h\"\nint u(acme::Y* p) { return p->v; }\n",
            ),
        ],
        &["dep_cfg.h", "dep.h"],
    );
    assert_eq!(cause(&out, ok), wa1, "V2c OWN_M->DEP_M: {:?}", out.causes);

    // V2d_ro: owned `#undef DEP_WANTS_Y` suppressing RO `dep_cfg.h`'s `#define`
    // across `#ifdef`, `#if defined(...)`, `#if DEP_WANTS_Y`, and `#ifndef ... #else`.
    for (label, dep_h, want_line) in [
        ("ifdef", "#ifdef DEP_WANTS_Y\n#include \"y.h\"\n#endif\n", 1u64),
        ("if-defined", "#if defined(DEP_WANTS_Y)\n#include \"y.h\"\n#endif\n", 1u64),
        ("if-left", "#if DEP_WANTS_Y\n#include \"y.h\"\n#endif\n", 1u64),
        ("ifndef-else", "#ifndef DEP_WANTS_Y\nint ok();\n#else\n#include \"y.h\"\n#endif\n", 3u64),
    ] {
        let (out, ok) = wp180_snippet_digest(
            &[
                ("y.h", y_h),
                ("dep_cfg.h", "#define DEP_WANTS_Y 1\n"),
                ("dep.h", dep_h),
                (
                    "main.cpp",
                    "#include \"y.h\"\n#include \"dep_cfg.h\"\n#undef DEP_WANTS_Y\n#include \"dep.h\"\nint u(acme::Y* p) { return p->v; }\n",
                ),
            ],
            &["dep_cfg.h", "dep.h"],
        );
        assert_eq!(cause(&out, ok), wa1, "V2d_ro ({label}): {:?}", out.causes);
        assert_eq!(
            out.skipped_group_opener,
            Some((b"/case/dep.h".to_vec(), want_line, 1)),
            "V2d_ro ({label}) opener"
        );
    }

    // V2d_redef_undef: RO defines DEP_WANTS_Y, owned redefines it then #undefs it.
    let (out, ok) = wp180_snippet_digest(
        &[
            ("y.h", y_h),
            ("dep_cfg.h", "#define DEP_WANTS_Y 1\n"),
            ("dep.h", "#ifdef DEP_WANTS_Y\n#include \"y.h\"\n#endif\n"),
            (
                "main.cpp",
                "#include \"y.h\"\n#include \"dep_cfg.h\"\n#define DEP_WANTS_Y 2\n#undef DEP_WANTS_Y\n#include \"dep.h\"\nint u(acme::Y* p) { return p->v; }\n",
            ),
        ],
        &["dep_cfg.h", "dep.h"],
    );
    assert_eq!(cause(&out, ok), wa1, "V2d_redef_undef: {:?}", out.causes);

    // V2d_cmd: `-DDEP_WANTS_Y=1` on command line, owned `#undef DEP_WANTS_Y`.
    let root = scratch::Scratch::from_root(common::work_root, "wp180-sweep-v2d-cmd").unwrap();
    std::fs::create_dir_all(root.join("own")).unwrap();
    std::fs::create_dir_all(root.join("dep")).unwrap();
    std::fs::write(root.join("own/y.h"), y_h).unwrap();
    std::fs::write(root.join("dep/dep.h"), "#ifdef DEP_WANTS_Y\n#include \"../own/y.h\"\n#endif\n")
        .unwrap();
    std::fs::write(
        root.join("main.cpp"),
        "#include \"own/y.h\"\n#undef DEP_WANTS_Y\n#include \"dep/dep.h\"\nint u(acme::Y* p) { return p->v; }\n",
    )
    .unwrap();
    let (out, ok) = wp180_disk_digest(&root, "main.cpp", &[b"-DDEP_WANTS_Y=1"], |_| {});
    assert_eq!(cause(&out, ok), wa1, "V2d_cmd: {:?}", out.causes);

    // V2d_pop_macro: owned push_macro before RO define + pop_macro restores undefined.
    let (out, ok) = wp180_snippet_digest(
        &[
            ("y.h", y_h),
            ("dep_cfg.h", "#define DEP_WANTS_Y 1\n"),
            ("dep.h", "#ifdef DEP_WANTS_Y\n#include \"y.h\"\n#endif\n"),
            (
                "main.cpp",
                "#include \"y.h\"\n#pragma push_macro(\"DEP_WANTS_Y\")\n#include \"dep_cfg.h\"\n#pragma pop_macro(\"DEP_WANTS_Y\")\n#include \"dep.h\"\nint u(acme::Y* p) { return p->v; }\n",
            ),
        ],
        &["dep_cfg.h", "dep.h"],
    );
    assert_eq!(cause(&out, ok), wa1, "V2d_pop_macro: {:?}", out.causes);

    // V2d_own_ctrl: owned define + owned undef of a macro never defined by RO/cmdline -> determinate.
    let (out, ok) = wp180_snippet_digest(
        &[
            (
                "dep.h",
                "#ifdef OWN_TMP\n#include \"never.h\"\n#endif\n#if defined(OWN_TMP)\n#include \"never2.h\"\n#endif\nnamespace dep_ns { int ok(); }\n",
            ),
            (
                "main.cpp",
                "#define OWN_TMP 1\n#undef OWN_TMP\n#include \"dep.h\"\nnamespace acme { struct Ok { int v; }; }\nint u(acme::Ok* p) { return p->v; }\n",
            ),
        ],
        &["dep.h"],
    );
    assert_eq!(cause(&out, ok), None, "V2d_own_ctrl: {:?}", out.causes);
    assert!(out.made.iter().any(|m| m.name == "acme::Ok"), "V2d_own_ctrl made");

    // V2d_ro_undef_ctrl: RO define + RO undef -> determinate.
    let (out, ok) = wp180_snippet_digest(
        &[
            ("dep_cfg.h", "#define DEP_WANTS_Y 1\n"),
            ("dep_off.h", "#undef DEP_WANTS_Y\n"),
            ("dep.h", "#ifdef DEP_WANTS_Y\n#include \"never.h\"\n#endif\n"),
            (
                "main.cpp",
                "#include \"dep_cfg.h\"\n#include \"dep_off.h\"\n#include \"dep.h\"\nnamespace acme { struct Ok { int v; }; }\nint u(acme::Ok* p) { return p->v; }\n",
            ),
        ],
        &["dep_cfg.h", "dep_off.h", "dep.h"],
    );
    assert_eq!(cause(&out, ok), None, "V2d_ro_undef_ctrl: {:?}", out.causes);
    assert!(out.made.iter().any(|m| m.name == "acme::Ok"), "V2d_ro_undef_ctrl made");

    // V2d_undef_after_ctrl: owned #undef happens AFTER dep.h already tested DEP_LATE -> determinate.
    let (out, ok) = wp180_snippet_digest(
        &[
            ("dep_cfg.h", "#define DEP_LATE 1\n"),
            ("dep.h", "#ifdef DEP_LATE\n#include \"never.h\"\n#endif\n"),
            (
                "main.cpp",
                "#include \"dep.h\"\n#include \"dep_cfg.h\"\n#undef DEP_LATE\nnamespace acme { struct Ok { int v; }; }\nint u(acme::Ok* p) { return p->v; }\n",
            ),
        ],
        &["dep_cfg.h", "dep.h"],
    );
    assert_eq!(cause(&out, ok), None, "V2d_undef_after_ctrl: {:?}", out.causes);
    assert!(out.made.iter().any(|m| m.name == "acme::Ok"), "V2d_undef_after_ctrl made");

    // V2e: #elif chains.
    // 1. Earlier taken branch read owned macro -> skipped #elif DEP_M (NotEvaluated) triggers WA1.
    let (out, ok) = wp180_snippet_digest(
        &[
            ("y.h", y_h),
            (
                "dep.h",
                "#define DEP_M 1\n#if 0\nint a();\n#elif OWN_M\nint b();\n#elif DEP_M\n#include \"y.h\"\n#endif\n",
            ),
            (
                "main.cpp",
                "#define OWN_M 1\n#include \"y.h\"\n#include \"dep.h\"\nint u(acme::Y* p) { return p->v; }\n",
            ),
        ],
        &["dep.h"],
    );
    assert_eq!(cause(&out, ok), wa1, "V2e earlier taken owned: {:?}", out.causes);
    assert_eq!(out.skipped_group_opener, Some((b"/case/dep.h".to_vec(), 6, 1)));

    // 2. Earlier false branch read owned macro -> skipped #if OWN_ZERO triggers WA1.
    let (out, ok) = wp180_snippet_digest(
        &[
            ("y.h", y_h),
            ("dep.h", "#if OWN_ZERO\n#include \"y.h\"\n#elif 1\nint b();\n#endif\n"),
            (
                "main.cpp",
                "#define OWN_ZERO 0\n#include \"y.h\"\n#include \"dep.h\"\nint u(acme::Y* p) { return p->v; }\n",
            ),
        ],
        &["dep.h"],
    );
    assert_eq!(cause(&out, ok), wa1, "V2e earlier false owned: {:?}", out.causes);
    assert_eq!(out.skipped_group_opener, Some((b"/case/dep.h".to_vec(), 1, 1)));

    // 3. Control: earlier taken branch is constant `#if 1`; skipped `#elif OWN_M` was NEVER evaluated -> determinate!
    let (out, ok) = wp180_snippet_digest(
        &[
            ("dep.h", "#if 1\nint b();\n#elif OWN_M\n#include \"never.h\"\n#endif\n"),
            (
                "main.cpp",
                "#define OWN_M 1\n#include \"dep.h\"\nnamespace acme { struct Ok { int v; }; }\nint u(acme::Ok* p) { return p->v; }\n",
            ),
        ],
        &["dep.h"],
    );
    assert_eq!(cause(&out, ok), None, "V2e unevaluated #elif OWN_M control: {:?}", out.causes);
    assert!(out.made.iter().any(|m| m.name == "acme::Ok"));

    // 4. Earlier false RO branch `#if DEP_ZERO`, second `#elif OWN_ZERO` false, `#else` taken -> WA1 at line 3.
    let (out, ok) = wp180_snippet_digest(
        &[
            ("y.h", y_h),
            (
                "dep.h",
                "#define DEP_ZERO 0\n#if DEP_ZERO\nint a();\n#elif OWN_ZERO\n#include \"y.h\"\n#else\nint c();\n#endif\n",
            ),
            (
                "main.cpp",
                "#define OWN_ZERO 0\n#include \"y.h\"\n#include \"dep.h\"\nint u(acme::Y* p) { return p->v; }\n",
            ),
        ],
        &["dep.h"],
    );
    assert_eq!(cause(&out, ok), wa1, "V2e RO false + owned #elif: {:?}", out.causes);
    assert_eq!(out.skipped_group_opener, Some((b"/case/dep.h".to_vec(), 4, 1)));
}

/// WP-180 FR2 adversarial sweep — Axis 3 (templates / instantiation):
/// - V3a: skipped template specialization in RO header controlled by owned macro -> WA1.
/// - V3b: control — skipped template specialization in RO header controlled by RO macro,
///   instantiated from owned TU with owned type -> determinate, owned type made.
/// - V3c: MF1 X-macro `.def` generating template specializations in both RO and owned
///   code -> determinate, owned specialization made.
#[test]
fn wp180_sweep_axis3_templates() {
    let wa1 = Some(Cause::Unsupported("ownership/skipped-group-reads-owned-macro"));
    let cause = |o: &Output, ok| o.causes.iter().find(|(k, _)| *k == ok).map(|(_, c)| *c);

    // V3a: owned macro suppresses a skipped group in RO dep.h: without an
    // `#include` (Kiln WP-3728) it is determinate; with an `#include` it refuses.
    let (out, ok) = wp180_snippet_digest(
        &[
            (
                "dep.h",
                "namespace dep_ns {\ntemplate <class T> struct Box { T v; };\n#ifndef OWN_NO_SPEC\ntemplate <> struct Box<int> { int v; int tag; };\n#endif\n}\n",
            ),
            (
                "main.cpp",
                "#define OWN_NO_SPEC 1\n#include \"dep.h\"\nnamespace acme { struct Own { int v; }; }\nint u(dep_ns::Box<int>* a, dep_ns::Box<acme::Own>* b) { return a->v + b->v.v; }\n",
            ),
        ],
        &["dep.h"],
    );
    assert_eq!(
        cause(&out, ok),
        None,
        "V3a template spec without #include (WP-3728): {:?}",
        out.causes
    );

    let (out, ok) = wp180_snippet_digest(
        &[
            ("extra.h", "\n"),
            (
                "dep.h",
                "namespace dep_ns {\ntemplate <class T> struct Box { T v; };\n#ifndef OWN_NO_SPEC\n#include \"extra.h\"\ntemplate <> struct Box<int> { int v; int tag; };\n#endif\n}\n",
            ),
            (
                "main.cpp",
                "#define OWN_NO_SPEC 1\n#include \"dep.h\"\nnamespace acme { struct Own { int v; }; }\nint u(dep_ns::Box<int>* a, dep_ns::Box<acme::Own>* b) { return a->v + b->v.v; }\n",
            ),
        ],
        &["dep.h"],
    );
    assert_eq!(cause(&out, ok), wa1, "V3a template spec with #include: {:?}", out.causes);
    assert_eq!(out.skipped_group_opener, Some((b"/case/dep.h".to_vec(), 3, 1)));

    // V3b (control): RO macro controls template specialization in RO dep.h,
    // instantiated from owned TU with owned acme::Own.
    let (out, ok) = wp180_snippet_digest(
        &[
            ("dep_cfg.h", "#define DEP_SPEC 1\n"),
            (
                "dep.h",
                "namespace dep_ns {\ntemplate <class T> struct Box { T v; };\n#ifdef DEP_SPEC\ntemplate <> struct Box<double> { double v; };\n#else\ntemplate <> struct Box<float> { float v; };\n#endif\n}\n",
            ),
            (
                "main.cpp",
                "#include \"dep_cfg.h\"\n#include \"dep.h\"\nnamespace acme { struct Own { int v; }; }\nint u(dep_ns::Box<acme::Own>* b) { return b->v.v; }\n",
            ),
        ],
        &["dep_cfg.h", "dep.h"],
    );
    assert_eq!(cause(&out, ok), None, "V3b control: {:?}", out.causes);
    assert!(out.made.iter().any(|m| m.name == "acme::Own"), "V3b made: {:?}", out.made);

    // V3c (MF1): X-macro .def with default `#ifndef DECL` generating template
    // specializations in both RO dep.h and owned main.cpp.
    let (out, ok) = wp180_snippet_digest(
        &[
            ("traits.def", "#ifndef DECL\n#define DECL(T)\n#endif\nDECL(int)\n#undef DECL\n"),
            (
                "dep.h",
                "namespace dep_ns {\ntemplate <class T> struct Trait { static constexpr int k = 0; };\n#define DECL(T) template <> struct Trait<T> { static constexpr int k = 1; };\n#include \"traits.def\"\n}\n",
            ),
            (
                "main.cpp",
                "namespace acme {\ntemplate <class T> struct Trait { static constexpr int k = 0; };\n#define DECL(T) template <> struct Trait<T> { static constexpr int k = 2; };\n#include \"traits.def\"\n}\n#include \"dep.h\"\nint u() { return acme::Trait<int>::k + dep_ns::Trait<int>::k; }\n",
            ),
        ],
        &["dep.h"],
    );
    assert_eq!(cause(&out, ok), None, "V3c MF1 template xmacro: {:?}", out.causes);
    assert!(out.made.iter().any(|m| m.name.contains("acme::Trait")), "V3c made: {:?}", out.made);
}

/// WP-180 FR2 adversarial sweep — Axis 4 (unnamed and inline namespaces):
/// - V4a: skipped group in anonymous namespace in RO header controlled by owned macro -> WA1.
/// - V4b: skipped group in inline namespace in RO header controlled by owned macro -> WA1.
/// - V4c: control — anonymous & inline namespaces in RO header controlled by RO/foreign macro -> determinate.
#[test]
fn wp180_sweep_axis4_unnamed_and_inline_scopes() {
    let wa1 = Some(Cause::Unsupported("ownership/skipped-group-reads-owned-macro"));
    let cause = |o: &Output, ok| o.causes.iter().find(|(k, _)| *k == ok).map(|(_, c)| *c);

    // V4a: anonymous namespace in RO header with owned-macro skipped group
    // (without `#include`: determinate under WP-3728; with `#include`: WA1).
    let (out, ok) = wp180_snippet_digest(
        &[
            ("dep.h", "namespace {\n#ifndef OWN_ANON\nint hidden() { return 1; }\n#endif\n}\n"),
            (
                "main.cpp",
                "#define OWN_ANON 1\n#include \"dep.h\"\nnamespace acme { struct Ok { int v; }; }\nint u(acme::Ok* p) { return p->v; }\n",
            ),
        ],
        &["dep.h"],
    );
    assert_eq!(cause(&out, ok), None, "V4a anon ns without #include (WP-3728): {:?}", out.causes);

    let (out, ok) = wp180_snippet_digest(
        &[
            ("extra.h", "\n"),
            (
                "dep.h",
                "namespace {\n#ifndef OWN_ANON\n#include \"extra.h\"\nint hidden() { return 1; }\n#endif\n}\n",
            ),
            (
                "main.cpp",
                "#define OWN_ANON 1\n#include \"dep.h\"\nnamespace acme { struct Ok { int v; }; }\nint u(acme::Ok* p) { return p->v; }\n",
            ),
        ],
        &["dep.h"],
    );
    assert_eq!(cause(&out, ok), wa1, "V4a anon ns with #include: {:?}", out.causes);
    assert_eq!(out.skipped_group_opener, Some((b"/case/dep.h".to_vec(), 2, 1)));

    // V4b: inline namespace in RO header with owned-macro `#ifdef ... #else`.
    let (out, ok) = wp180_snippet_digest(
        &[
            ("y.h", "#pragma once\nnamespace acme { struct Y { int v; }; }\n"),
            (
                "dep.h",
                "inline namespace v1 {\n#ifdef OWN_V1\nint f();\n#else\n#include \"y.h\"\n#endif\n}\n",
            ),
            (
                "main.cpp",
                "#define OWN_V1 1\n#include \"y.h\"\n#include \"dep.h\"\nint u(acme::Y* p) { return p->v; }\n",
            ),
        ],
        &["dep.h"],
    );
    assert_eq!(cause(&out, ok), wa1, "V4b inline ns: {:?}", out.causes);
    assert_eq!(out.skipped_group_opener, Some((b"/case/dep.h".to_vec(), 4, 1)));

    // V4c (control): anonymous + inline namespaces in RO header controlled by RO/undefined macros.
    let (out, ok) = wp180_snippet_digest(
        &[
            (
                "dep.h",
                "#define DEP_V1 1\nnamespace {\n#ifdef _WIN32\nint win();\n#endif\n}\ninline namespace v1 {\n#if DEP_V1\nint f();\n#else\nint g();\n#endif\n}\n",
            ),
            (
                "main.cpp",
                "#include \"dep.h\"\nnamespace acme { struct Ok { int v; }; }\nint u(acme::Ok* p) { return p->v; }\n",
            ),
        ],
        &["dep.h"],
    );
    assert_eq!(cause(&out, ok), None, "V4c control: {:?}", out.causes);
    assert!(out.made.iter().any(|m| m.name == "acme::Ok"));
}

/// WP-180 FR2 adversarial sweep — Axis 5 (nesting):
/// - V5a: control — nested `#ifdef OWN_M` inside skipped `#if 0` and `#ifdef _WIN32`
///   (`Dead`, never evaluated) must NOT spuriously trigger WA1.
/// - V5b: outer active owned macro with inner skipped owned macro (WA1 at inner),
///   outer active owned macro with `#else` (WA1 at outer `#else`), and outer active
///   owned macro (no `#else`) with inner `#if 0` (determinate control).
/// - V5c: compound `reads_earlier_self` + foreign owned macro `Y_H` on RO chain -> WA1.
/// - V5d: W1 + nested `#include "z.h"` inside taken branch beside skipped `#else` in
///   tainted `x.h` -> `z.h` is `fixed M` AND W1 triggers at `#else`.
#[test]
#[allow(clippy::too_many_lines, reason = "sweep test covering V5a-V5d nesting cases")]
fn wp180_sweep_axis5_nesting() {
    use slip_digest::FixedAs;

    let wa1 = Some(Cause::Unsupported("ownership/skipped-group-reads-owned-macro"));
    let w1 = Some(Cause::Unsupported("ownership/skipped-group-in-tainted-file"));
    let cause = |o: &Output, ok| o.causes.iter().find(|(k, _)| *k == ok).map(|(_, c)| *c);

    // V5a (control): nested `#ifdef OWN_M` inside `#if 0` and `#ifdef _WIN32` (Dead).
    let (out, ok) = wp180_snippet_digest(
        &[
            (
                "dep.h",
                "#if 0\n#ifdef OWN_M\n#include \"never.h\"\n#endif\n#endif\n#ifdef _WIN32\n#ifdef OWN_M\n#include \"never2.h\"\n#endif\n#endif\nnamespace dep_ns { int ok(); }\n",
            ),
            (
                "main.cpp",
                "#define OWN_M 1\n#include \"dep.h\"\nnamespace acme { struct Ok { int v; }; }\nint u(acme::Ok* p) { return p->v; }\n",
            ),
        ],
        &["dep.h"],
    );
    assert_eq!(cause(&out, ok), None, "V5a dead inner control: {:?}", out.causes);
    assert!(out.made.iter().any(|m| m.name == "acme::Ok"));

    // V5b.1: outer active owned macro + inner skipped owned macro (with `#include`) -> WA1 at inner line 2.
    let (out, ok) = wp180_snippet_digest(
        &[
            ("extra.h", "\n"),
            (
                "dep.h",
                "#ifdef OWN_OUTER\n#ifndef OWN_INNER\n#include \"extra.h\"\nint skipped();\n#endif\n#endif\n",
            ),
            (
                "main.cpp",
                "#define OWN_OUTER 1\n#define OWN_INNER 1\n#include \"dep.h\"\nnamespace acme { struct Ok { int v; }; }\nint u(acme::Ok* p) { return p->v; }\n",
            ),
        ],
        &["dep.h"],
    );
    assert_eq!(cause(&out, ok), wa1, "V5b.1 inner owned: {:?}", out.causes);
    assert_eq!(out.skipped_group_opener, Some((b"/case/dep.h".to_vec(), 2, 1)));

    // V5b.2: outer active owned macro with taken inner `#if 1` and outer skipped `#else` (with `#include`) -> WA1 at `#else`.
    let (out, ok) = wp180_snippet_digest(
        &[
            ("extra.h", "\n"),
            ("dep_sub.h", "int sub_ok();\n"),
            (
                "dep.h",
                "#ifdef OWN_OUTER\n#if 1\n#include \"dep_sub.h\"\n#endif\n#else\n#include \"extra.h\"\nint never();\n#endif\n",
            ),
            (
                "main.cpp",
                "#define OWN_OUTER 1\n#include \"dep.h\"\nnamespace acme { struct Ok { int v; }; }\nint u(acme::Ok* p) { return p->v; }\n",
            ),
        ],
        &["dep.h", "dep_sub.h"],
    );
    assert_eq!(cause(&out, ok), wa1, "V5b.2 outer #else: {:?}", out.causes);
    assert_eq!(out.skipped_group_opener, Some((b"/case/dep.h".to_vec(), 5, 1)));

    // V5b.3 (control): outer active owned macro (no `#else`) with inner `#if 0` -> determinate.
    let (out, ok) = wp180_snippet_digest(
        &[
            ("dep.h", "#ifdef OWN_OUTER\n#if 0\nint never();\n#endif\n#endif\n"),
            (
                "main.cpp",
                "#define OWN_OUTER 1\n#include \"dep.h\"\nnamespace acme { struct Ok { int v; }; }\nint u(acme::Ok* p) { return p->v; }\n",
            ),
        ],
        &["dep.h"],
    );
    assert_eq!(cause(&out, ok), None, "V5b.3 outer active + inner #if 0: {:?}", out.causes);

    // V5c: compound `reads_earlier_self` + foreign owned macro `Y_H` on RO chain.
    // Instance 0 of own.h has NO skipped conds (enters empty.h); Instance 1 from
    // dep.h skips `#if !defined(OWN_G) || !defined(Y_H)` reading BOTH own.h's OWN_G
    // and y.h's Y_H, hiding `#include M` ("y.h"). Must trigger WA1!
    let (out, ok) = wp180_snippet_digest(
        &[
            ("empty.h", "\n"),
            ("y.h", "#pragma once\n#define Y_H 1\nnamespace acme { struct Y { int v; }; }\n"),
            (
                "own.h",
                "#if !defined(OWN_G) || !defined(Y_H)\n#include M\n#endif\n#define OWN_G 1\n",
            ),
            ("dep.h", "#undef M\n#define M \"y.h\"\n#include \"own.h\"\n"),
            (
                "main.cpp",
                "#define M \"empty.h\"\n#include \"own.h\"\n#include \"y.h\"\n#include \"dep.h\"\nint u(acme::Y* p) { return p->v; }\n",
            ),
        ],
        &["dep.h"],
    );
    assert_eq!(cause(&out, ok), wa1, "V5c compound self+foreign owned macro: {:?}", out.causes);
    assert_eq!(out.skipped_group_opener, Some((b"/case/own.h".to_vec(), 1, 1)));

    // V5d: W1 + nested `#include "z.h"` inside taken branch beside skipped `#else` in tainted x.h.
    let (out, ok) = wp180_snippet_digest(
        &[
            ("z.h", "#pragma once\nnamespace acme { struct Z { int v; }; }\n"),
            ("y.h", "#pragma once\nnamespace acme { struct Y { int v; }; }\n"),
            ("x.h", "#pragma once\n#if 1\n#include \"z.h\"\n#else\n#include \"y.h\"\n#endif\n"),
            ("dep.h", "#include \"x.h\"\n"),
            (
                "main.cpp",
                "#include \"x.h\"\n#include \"y.h\"\n#include \"dep.h\"\nint u(acme::Z* z, acme::Y* y) { return z->v + y->v; }\n",
            ),
        ],
        &["dep.h"],
    );
    assert_eq!(cause(&out, ok), w1, "V5d W1: {:?}", out.causes);
    assert_eq!(out.skipped_group_opener, Some((b"/case/x.h".to_vec(), 4, 1)));
    assert!(
        out.fixed.iter().any(|f| f.as_ == FixedAs::M && f.name == "acme::Z"),
        "V5d: z.h included in taken branch of tainted x.h must be fixed M: {:?}",
        out.fixed
    );
}

/// WP-180 FR2 adversarial sweep — Axis 6 (both orders & MF2 import-only):
/// - V6a: `#include "dep.h"` BEFORE vs AFTER `#define OWN_M`.
/// - V6b: `#if OWN_M ... #else ... #endif` with `OWN_M=1` (skipped `#else`) vs
///   `OWN_M=0` (skipped `#if`).
/// - V6c.1: MF2 header-unit `import` WITHOUT prior direct `#include`.
#[test]
fn wp180_sweep_axis6_both_orders_and_mf2() {
    use slip_digest::FixedAs;

    let wa1 = Some(Cause::Unsupported("ownership/skipped-group-reads-owned-macro"));
    let cause = |o: &Output, ok| o.causes.iter().find(|(k, _)| *k == ok).map(|(_, c)| *c);
    let y_h = "#pragma once\nnamespace acme { struct Y { int v; }; }\n";

    // V6a.1: #include "dep.h" BEFORE #define OWN_M -> #ifndef OWN_M is Taken -> determinate, Y fixed M.
    let (out, ok) = wp180_snippet_digest(
        &[
            ("y.h", y_h),
            ("dep.h", "#ifndef OWN_M\n#include \"y.h\"\n#endif\n"),
            (
                "main.cpp",
                "#include \"dep.h\"\n#define OWN_M 1\nint u(acme::Y* p) { return p->v; }\n",
            ),
        ],
        &["dep.h"],
    );
    assert_eq!(cause(&out, ok), None, "V6a before #define: {:?}", out.causes);
    assert!(out.fixed.iter().any(|f| f.as_ == FixedAs::M && f.name == "acme::Y"));
    assert!(out.made.is_empty());

    // V6a.2: #include "dep.h" AFTER #define OWN_M -> #ifndef OWN_M is NotTaken -> WA1.
    let (out, ok) = wp180_snippet_digest(
        &[
            ("y.h", y_h),
            ("dep.h", "#ifndef OWN_M\n#include \"y.h\"\n#endif\n"),
            (
                "main.cpp",
                "#include \"y.h\"\n#define OWN_M 1\n#include \"dep.h\"\nint u(acme::Y* p) { return p->v; }\n",
            ),
        ],
        &["dep.h"],
    );
    assert_eq!(cause(&out, ok), wa1, "V6a after #define: {:?}", out.causes);
    assert_eq!(out.skipped_group_opener, Some((b"/case/dep.h".to_vec(), 1, 1)));

    // V6b: #if taken / #else skipped vs #if skipped / #else taken (with `#include`).
    for (val, want_line) in [(1, 3u64), (0, 1u64)] {
        let main_cpp = format!(
            "#define OWN_M {val}\n#include \"dep.h\"\nnamespace acme {{ struct Ok {{ int v; }}; }}\nint u(acme::Ok* p) {{ return p->v; }}\n"
        );
        let (out, ok) = wp180_snippet_digest(
            &[
                ("extra.h", "\n"),
                ("dep.h", "#if OWN_M\n#include \"extra.h\"\n#else\n#include \"extra.h\"\n#endif\n"),
                ("main.cpp", &main_cpp),
            ],
            &["dep.h"],
        );
        assert_eq!(cause(&out, ok), wa1, "V6b OWN_M={val}: {:?}", out.causes);
        assert_eq!(out.skipped_group_opener, Some((b"/case/dep.h".to_vec(), want_line, 1)));
    }

    // V6c.1 (MF2): header-unit import ONLY from dep/dep.h (no direct #include in main.cpp).
    let root =
        scratch::Scratch::from_root(common::work_root, "wp180-sweep-v6c-import-only").unwrap();
    std::fs::create_dir_all(root.join("own")).unwrap();
    std::fs::create_dir_all(root.join("dep")).unwrap();
    std::fs::write(
        root.join("own/own.h"),
        "#pragma once\nnamespace acme { struct ImpOnly { int v; }; }\n",
    )
    .unwrap();
    std::fs::write(root.join("dep/dep.h"), "import \"../own/own.h\";\n").unwrap();
    std::fs::write(
        root.join("main.cpp"),
        "#include \"dep/dep.h\"\nint use(acme::ImpOnly* p) { return p->v; }\n",
    )
    .unwrap();
    let (out, _) = wp180_disk_digest(&root, "main.cpp", &[], |_| {});
    assert!(out.made.is_empty(), "V6c.1 must not be made: {:?}", out.made);
    assert!(
        out.fixed.iter().any(|f| f.as_ == FixedAs::M && f.name == "acme::ImpOnly"),
        "V6c.1 must be fixed M: {:?}",
        out.fixed
    );
}

/// WP-180 FR2 adversarial sweep — Axis 6 / MF2 (`V6c.2`):
/// `imported_skipped_conds` with `import_at` inside a skip-tainted owned file
/// `x.h` must still trigger W1 (`ownership/skipped-group-in-tainted-file`).
#[test]
fn wp180_sweep_axis6_mf2_tainted_import_site() {
    use slip_kiln::inclusions::ImportedSkippedCond;
    use slip_kiln::snippet::{Extra, Snippet, parse_with_tables};
    use slip_model::keys::{Key, KeyKind, Name, Parent, Rule};

    let w1 = Some(Cause::Unsupported("ownership/skipped-group-in-tainted-file"));
    let table = RuleTable::new(vec![Rule {
        parent: Parent::Root,
        kind: KeyKind::Namespace,
        name: Name::Identifier(b"acme".to_vec()),
        disc: None,
        to_parent: Parent::Root,
        to_name: Name::Identifier(b"legacy".to_vec()),
    }])
    .expect("table");
    let ownership = Ownership {
        owned: vec![b"/case".to_vec()],
        readonly: vec![b"/case/dep.h".to_vec()],
        rebuilt: Vec::new(),
    };
    let order_key =
        Key { parent: Parent::Root, kind: KeyKind::Order, name: Name::Order, disc: None }.id();
    std::thread::Builder::new()
        .stack_size(slip_digest::STACK_SIZE)
        .spawn(move || {
            let files = [
                ("x.h", "#pragma once\nnamespace acme { struct X { int v; }; }\n"),
                ("other.h", "#pragma once\nnamespace acme { struct O { int v; }; }\n"),
                ("dep.h", "#include \"x.h\"\n"),
                (
                    "main.cpp",
                    "#include \"x.h\"\n#include \"other.h\"\n#include \"dep.h\"\nint u(acme::X* x, acme::O* o) { return x->v + o->v; }\n",
                ),
            ];
            let snip = Snippet { files: &files, main: "main.cpp", include: &[""], std: "c++20" };
            parse_with_tables(&snip, &Extra::default(), |p| {
                let subj = |f: slip_kiln::kiln::source::FileId| -> Vec<u8> {
                    let n = p.sm.file_name(f);
                    if n.starts_with('<') { Vec::new() } else { format!("/case/{n}").into_bytes() }
                };
                let find =
                    |want: &str| p.sm.file_ids().find(|&f| p.sm.file_name(f) == want).unwrap();
                let (x_file, other_file) = (find("x.h"), find("other.h"));
                let mut inc = p.inclusions().clone();
                // import_at is in x.h (owned by path, clear include chain, but tainted by dep.h!).
                inc.imported_skipped_conds.push(ImportedSkippedCond {
                    hash: p.sm.loc(other_file, 0),
                    cond: slip_kiln::inclusions::NO_COND,
                    file: Some(other_file),
                    import_at: p.sm.loc(x_file, 0),
                    read_def_files: Vec::new(),
                    has_skipped_inc: true,
                });
                let ro = ReadOnlyFiles::new(Some(&ownership), p.sm, &subj);
                let opts = Options {
                    rules: &table,
                    read_only: ReadOnly::files(&ro),
                    existing: &[],
                    existing_local: &[],
                    existing_openings: &[],
                    detail: Detail::All,
                    names: true,
                    rule_use: true,
                    reach_net: false,
                    owned_lists: false,
                };
                let out = slip_digest::digest(
                    &Input {
                        ast: p.ast,
                        sm: p.sm,
                        subject_path: &subj,
                        inclusions: Some(&inc),
                    },
                    &opts,
                );
                assert_eq!(
                    out.causes.iter().find(|(k, _)| *k == order_key).map(|(_, c)| *c),
                    w1,
                    "V6c.2 imported_skipped_conds from tainted x.h must trigger W1: {:?}",
                    out.causes
                );
            })
            .expect("snippet parses");
        })
        .unwrap()
        .join()
        .unwrap();
}

/// A fresh real-disk case with `own/` and `dep/` (read-only
/// under [`wp180_disk_digest`]).
fn wp180_disk_case(name: &str, files: &[(&str, &str)]) -> scratch::Scratch {
    let scratch = scratch::Scratch::from_root(common::work_root, name).unwrap();
    wp180_write_case(scratch.path(), files);
    scratch
}

fn wp180_write_case(root: &Path, files: &[(&str, &str)]) {
    std::fs::create_dir_all(root.join("own")).unwrap();
    std::fs::create_dir_all(root.join("dep")).unwrap();
    for (path, text) in files {
        std::fs::write(root.join(path), text).unwrap();
    }
}

/// WP-180 fix round 3, SF-C1 (review C probes K1, K2, K3) and the
/// command-line variants: a command-line or predefined definition is not
/// owned, so a skipped read-only group whose condition reads a macro
/// defined, or left undefined, by a build's command line may be taken in
/// the dependency's build: `spec/verify.md` §9.2 named limit (b). Since
/// WP-216 a group that holds a skipped inclusion is indeterminate
/// (`kiln/skipped-include-rows`): in K1 and K2 the dependency's build
/// (without `-DOWN_H` / `-DDEP_NO_OWN`) includes `own/own.h`, and
/// `acme::T` is `made` behind that cause. An owned `#undef` / `#define` of a command-line macro
/// (K3, V11b) is refused.
#[test]
fn wp180_fr3_command_line_macros_are_a_named_limit() {
    let wa1 = Some(Cause::Unsupported("ownership/skipped-group-reads-owned-macro"));
    // Limit (iii) since WP-216 (operator decision D2): a group that holds a
    // skipped inclusion is indeterminate; one without is counted and noted.
    let iii = Some(Cause::Unsupported("kiln/skipped-include-rows"));
    let cause = |o: &Output, ok| o.causes.iter().find(|(k, _)| *k == ok).map(|(_, c)| *c);
    let own = "#pragma once\nnamespace acme { struct T { int v; }; }\n";
    let main =
        "#include \"own/own.h\"\n#include \"dep/dep.h\"\nint u(acme::T* p) { return p->v; }\n";
    let made = |o: &Output| o.made.iter().any(|m| m.name == "acme::T");

    // K1: the external guard on the observer's command line (named limit).
    let root = wp180_disk_case(
        "wp180-fr3-k1",
        &[
            ("own/own.h", own),
            (
                "dep/dep.h",
                "#ifndef OWN_H\n#include \"../own/own.h\"\n#endif\nnamespace dep_ns { void k(); }\n",
            ),
            ("main.cpp", main),
        ],
    );
    let (out, ok) = wp180_disk_digest(&root, "main.cpp", &[b"-DOWN_H"], |_| {});
    assert_eq!(cause(&out, ok), iii, "K1: {:?}", out.causes);
    assert!(made(&out), "K1 (named limit (b), known wrong): {:?}", out.made);
    assert_eq!(
        out.cmdline_skipped_groups.len(),
        1,
        "K1 cmdline note: {:?}",
        out.cmdline_skipped_groups
    );
    assert_eq!(out.cmdline_skipped_groups[0].macros, vec!["OWN_H"]);
    assert_eq!((out.cmdline_skipped_groups[0].line, out.cmdline_skipped_groups[0].count), (1, 1));

    // K2: a dependency switch on the observer's command line (named limit).
    let dep2 =
        "#ifndef DEP_NO_OWN\n#include \"../own/own.h\"\n#endif\nnamespace dep_ns { void k(); }\n";
    let root = wp180_disk_case(
        "wp180-fr3-k2",
        &[("own/own.h", own), ("dep/dep.h", dep2), ("main.cpp", main)],
    );
    let (out, ok) = wp180_disk_digest(&root, "main.cpp", &[b"-DDEP_NO_OWN"], |_| {});
    assert_eq!(cause(&out, ok), iii, "K2: {:?}", out.causes);
    assert!(made(&out), "K2 (named limit (b), known wrong): {:?}", out.made);
    assert_eq!(
        out.cmdline_skipped_groups.len(),
        1,
        "K2 cmdline note: {:?}",
        out.cmdline_skipped_groups
    );
    assert_eq!(out.cmdline_skipped_groups[0].macros, vec!["DEP_NO_OWN"]);

    // K3: an owned #undef and #define of the command-line macro: refused.
    let main3 = format!("#undef DEP_NO_OWN\n#define DEP_NO_OWN 1\n{main}");
    let root = wp180_disk_case(
        "wp180-fr3-k3",
        &[("own/own.h", own), ("dep/dep.h", dep2), ("main.cpp", &main3)],
    );
    let (out, ok) = wp180_disk_digest(&root, "main.cpp", &[b"-DDEP_NO_OWN"], |_| {});
    assert_eq!(cause(&out, ok), wa1, "K3: {:?}", out.causes);
    assert!(
        out.cmdline_skipped_groups.is_empty(),
        "K3 refused, not cmdline: {:?}",
        out.cmdline_skipped_groups
    );

    // V11: `-D` then `-U` on the command line: the name is left undefined
    // by the command line, not cleared by an owned directive (named limit).
    let dep11 =
        "#ifdef DEP_WANT_Y\n#include \"../own/own.h\"\n#endif\nnamespace dep_ns { void k(); }\n";
    let root = wp180_disk_case(
        "wp180-fr3-v11",
        &[("own/own.h", own), ("dep/dep.h", dep11), ("main.cpp", main)],
    );
    let (out, ok) =
        wp180_disk_digest(&root, "main.cpp", &[b"-DDEP_WANT_Y=1", b"-UDEP_WANT_Y"], |_| {});
    assert_eq!(cause(&out, ok), iii, "V11: {:?}", out.causes);
    assert!(made(&out), "V11: {:?}", out.made);
    assert_eq!(
        out.cmdline_skipped_groups.len(),
        1,
        "V11 cmdline note: {:?}",
        out.cmdline_skipped_groups
    );
    assert_eq!(out.cmdline_skipped_groups[0].macros, vec!["DEP_WANT_Y"]);

    // V11b: an owned #undef of a command-line definition (WA-C2): refused.
    let main11b = "#include \"own/own.h\"\n#undef DEP_WANT_Y\n#include \"dep/dep.h\"\nint u(acme::T* p) { return p->v; }\n";
    let root = wp180_disk_case(
        "wp180-fr3-v11b",
        &[("own/own.h", own), ("dep/dep.h", dep11), ("main.cpp", main11b)],
    );
    let (out, ok) = wp180_disk_digest(&root, "main.cpp", &[b"-DDEP_WANT_Y=1"], |_| {});
    assert_eq!(cause(&out, ok), wa1, "V11b: {:?}", out.causes);
    assert!(
        out.cmdline_skipped_groups.is_empty(),
        "V11b refused, not cmdline: {:?}",
        out.cmdline_skipped_groups
    );
}

/// WP-180 limit (iii) option (c) adversarial variant sweep across macro
/// origins (`-D`, `-U`, `-U -D`, `<built-in>` predefines, read-only override,
/// `push_macro`/`pop_macro`), directive forms (`#if`, `#ifdef`/`#else`,
/// `#ifndef`, `#elif`), owned vs read-only headers & chains & main file,
/// compound conditions, multiplicity, and mixed owned+cmdline headers.
#[allow(clippy::too_many_lines, reason = "12-case adversarial variant sweep for limit (iii)")]
#[test]
fn wp180_limit_iii_cmdline_skipped_variants() {
    let wa1 = Some(Cause::Unsupported("ownership/skipped-group-reads-owned-macro"));
    // Limit (iii) since WP-216 (operator decision D2): a group that holds a
    // skipped inclusion is indeterminate; one without is counted and noted.
    let iii = Some(Cause::Unsupported("kiln/skipped-include-rows"));
    let cause = |o: &Output, ok| o.causes.iter().find(|(k, _)| *k == ok).map(|(_, c)| *c);
    let own = "#pragma once\nnamespace acme { struct T { int v; }; }\n";
    let main =
        "#include \"own/own.h\"\n#include \"dep/dep.h\"\nint u(acme::T* p) { return p->v; }\n";

    // 1. Plain `-U` (never defined, N-F1 / f11) on `#ifdef` -> NOT counted!
    //    `-U` ending a predefine (`-U__linux__`) or ending `-D` -> counted!
    let dep_u = "#if !defined(OTHER_FLAG) || OTHER_FLAG\n#endif\n\
                 #ifdef DEP_WANT_Y\n#include \"../own/own.h\"\n#endif\n\
                 namespace dep_ns { void k(); }\n";
    let root = wp180_disk_case(
        "wp180-iii-plain-u",
        &[("own/own.h", own), ("dep/dep.h", dep_u), ("main.cpp", main)],
    );
    let (out, ok) = wp180_disk_digest(&root, "main.cpp", &[b"-UDEP_WANT_Y"], |_| {});
    assert_eq!(cause(&out, ok), None);
    assert!(
        out.cmdline_skipped_groups.is_empty(),
        "N-F1 (f11): plain -U ending nothing must not count: {:?}",
        out.cmdline_skipped_groups
    );
    // Also with an unrelated `-D` read by a taken cond (so `has_cmdline` is true):
    // plain `-U` ending nothing must still NOT set `cmdline_undef`!
    let (out, ok) =
        wp180_disk_digest(&root, "main.cpp", &[b"-DOTHER_FLAG=1", b"-UDEP_WANT_Y"], |_| {});
    assert_eq!(cause(&out, ok), None);
    assert!(
        out.cmdline_skipped_groups.is_empty(),
        "N-F1 (f11 + other -D): plain -U ending nothing must not count: {:?}",
        out.cmdline_skipped_groups
    );
    let (out, ok) =
        wp180_disk_digest(&root, "main.cpp", &[b"-DDEP_WANT_Y=1", b"-UDEP_WANT_Y"], |_| {});
    assert_eq!(cause(&out, ok), iii);
    assert_eq!(out.cmdline_skipped_groups.len(), 1);
    assert_eq!(out.cmdline_skipped_groups[0].macros, vec!["DEP_WANT_Y"]);
    assert_eq!((out.cmdline_skipped_groups[0].line, out.cmdline_skipped_groups[0].count), (3, 1));
    let dep_u_predef =
        "#ifdef __linux__\n#include \"../own/own.h\"\n#endif\nnamespace dep_ns { void k(); }\n";
    let root = wp180_disk_case(
        "wp180-iii-u-predef",
        &[("own/own.h", own), ("dep/dep.h", dep_u_predef), ("main.cpp", main)],
    );
    let (out, ok) = wp180_disk_digest(&root, "main.cpp", &[b"-U__linux__"], |_| {});
    assert_eq!(cause(&out, ok), iii);
    assert_eq!(out.cmdline_skipped_groups.len(), 1);
    assert_eq!(out.cmdline_skipped_groups[0].macros, vec!["__linux__"]);

    // 2. `-U` then `-D` on `#ifndef` -> counted + noted, indeterminate
    // (the group holds an `#include`).
    let dep_ud =
        "#ifndef DEP_NO_Y\n#include \"../own/own.h\"\n#endif\nnamespace dep_ns { void k(); }\n";
    let root = wp180_disk_case(
        "wp180-iii-u-then-d",
        &[("own/own.h", own), ("dep/dep.h", dep_ud), ("main.cpp", main)],
    );
    let (out, ok) = wp180_disk_digest(&root, "main.cpp", &[b"-UDEP_NO_Y", b"-DDEP_NO_Y=1"], |_| {});
    assert_eq!(cause(&out, ok), iii);
    assert_eq!(out.cmdline_skipped_groups.len(), 1);
    assert_eq!(out.cmdline_skipped_groups[0].macros, vec!["DEP_NO_Y"]);

    // 3. `<built-in>` predefines (`__cplusplus`, `_WIN32`, `__linux__`) -> ZERO cmdline groups!
    let dep_predef = "#ifndef __cplusplus\nint never1();\n#endif\n\
                      #ifdef _WIN32\nint never2();\n#endif\n\
                      #if !defined(__cplusplus)\nint never3();\n#endif\n\
                      namespace dep_ns { void k(); }\n";
    let root = wp180_disk_case(
        "wp180-iii-predef",
        &[("own/own.h", own), ("dep/dep.h", dep_predef), ("main.cpp", main)],
    );
    let (out, ok) = wp180_disk_digest(&root, "main.cpp", &[], |_| {});
    assert_eq!(cause(&out, ok), None);
    assert!(
        out.cmdline_skipped_groups.is_empty(),
        "predefines must not count as cmdline: {:?}",
        out.cmdline_skipped_groups
    );

    // 4. Directive forms: `#ifdef ... #else`, `#if ... #elif ... #else`, `#if 0 / #elif defined(CMD) / #else`.
    let dep_forms = "#ifdef CMD_A\nint a_on();\n#else\nint a_off();\n#endif\n\
                     #if CMD_B == 1\nint b1();\n#elif CMD_C\nint b2();\n#else\nint b3();\n#endif\n\
                     #if 0\nint zero();\n#elif defined(CMD_D)\nint d_on();\n#else\nint d_off();\n#endif\n\
                     namespace dep_ns { void k(); }\n";
    let root = wp180_disk_case(
        "wp180-iii-forms",
        &[("own/own.h", own), ("dep/dep.h", dep_forms), ("main.cpp", main)],
    );
    let (out, ok) =
        wp180_disk_digest(&root, "main.cpp", &[b"-DCMD_A=1", b"-DCMD_B=1", b"-DCMD_D=1"], |_| {});
    // No skipped inclusion in the group: counted and noted, determinate.
    assert_eq!(cause(&out, ok), None);
    // Skipped sites: line 3 (#else of CMD_A), line 8 (#elif of CMD_B), line 10 (#else of CMD_B),
    // line 17 (#else of CMD_D). Line 13 (#if 0) read no cmdline macro so must NOT be recorded!
    let lines_and_macros: Vec<(u64, Vec<String>)> =
        out.cmdline_skipped_groups.iter().map(|g| (g.line, g.macros.clone())).collect();
    assert_eq!(
        lines_and_macros,
        vec![
            (3, vec!["CMD_A".to_owned()]),
            (8, vec!["CMD_B".to_owned()]),
            (10, vec!["CMD_B".to_owned()]),
            (17, vec!["CMD_D".to_owned()]),
        ],
        "unexpected sites: {:?}",
        out.cmdline_skipped_groups
    );

    // 5. Compound `-DA=1 -DB=1` -> one site with sorted `["A", "B"]`; compound owned + cmdline -> refused, not cmdline.
    let dep_cmp = "#if !defined(B_CMD) && !defined(A_CMD)\nint skipped();\n#endif\n\
                   namespace dep_ns { void k(); }\n";
    let root = wp180_disk_case(
        "wp180-iii-compound",
        &[("own/own.h", own), ("dep/dep.h", dep_cmp), ("main.cpp", main)],
    );
    let (out, ok) = wp180_disk_digest(&root, "main.cpp", &[b"-DB_CMD=1", b"-DA_CMD=1"], |_| {});
    // No skipped inclusion in the group: counted and noted, determinate.
    assert_eq!(cause(&out, ok), None);
    assert_eq!(out.cmdline_skipped_groups.len(), 1);
    assert_eq!(out.cmdline_skipped_groups[0].macros, vec!["A_CMD", "B_CMD"]);

    let dep_own_cmd = "#if !defined(OWN_M) && !defined(CMD_M)\n#include \"../own/own.h\"\nint skipped();\n#endif\n\
                       namespace dep_ns { void k(); }\n";
    let main_own = format!("#define OWN_M 1\n{main}");
    let root = wp180_disk_case(
        "wp180-iii-own-and-cmd",
        &[("own/own.h", own), ("dep/dep.h", dep_own_cmd), ("main.cpp", &main_own)],
    );
    let (out, ok) = wp180_disk_digest(&root, "main.cpp", &[b"-DCMD_M=1"], |_| {});
    assert_eq!(cause(&out, ok), wa1);
    assert!(
        out.cmdline_skipped_groups.is_empty(),
        "already refused: {:?}",
        out.cmdline_skipped_groups
    );

    // 6. Two separate groups in one read-only header: group 1 hits owned (refused),
    // group 2 hits `-D` (still counted & noted!).
    let dep_both = "#ifdef OWN_M\n#else\n#include \"../own/own.h\"\nint g1();\n#endif\n\
                    #ifndef CMD_M\nint g2();\n#endif\n\
                    namespace dep_ns { void k(); }\n";
    let root = wp180_disk_case(
        "wp180-iii-both-groups",
        &[("own/own.h", own), ("dep/dep.h", dep_both), ("main.cpp", &main_own)],
    );
    let (out, ok) = wp180_disk_digest(&root, "main.cpp", &[b"-DCMD_M=1"], |_| {});
    assert_eq!(cause(&out, ok), wa1);
    assert_eq!(out.cmdline_skipped_groups.len(), 1);
    assert_eq!(
        (out.cmdline_skipped_groups[0].line, out.cmdline_skipped_groups[0].macros.as_slice()),
        (6, &["CMD_M".to_owned()][..])
    );

    // 7. Read-only `#undef` of `-D` and read-only `#define` overriding `-D -U`: NOT cmdline.
    let dep_override = "#undef CMD_D\n#ifdef CMD_D\nint s1();\n#endif\n\
                        #define CMD_U 1\n#ifndef CMD_U\nint s2();\n#endif\n\
                        namespace dep_ns { void k(); }\n";
    let root = wp180_disk_case(
        "wp180-iii-ro-override",
        &[("own/own.h", own), ("dep/dep.h", dep_override), ("main.cpp", main)],
    );
    let (out, ok) =
        wp180_disk_digest(&root, "main.cpp", &[b"-DCMD_D=1", b"-DCMD_U=1", b"-UCMD_U"], |_| {});
    assert_eq!(cause(&out, ok), None);
    assert!(out.cmdline_skipped_groups.is_empty(), "{:?}", out.cmdline_skipped_groups);

    // 8. `push_macro`/`pop_macro` restoring `-D` and restoring `-D -U` in read-only header -> counted!
    let dep_pushpop = "#pragma push_macro(\"CMD_D\")\n#undef CMD_D\n#pragma pop_macro(\"CMD_D\")\n\
                       #ifndef CMD_D\nint s1();\n#endif\n\
                       #pragma push_macro(\"CMD_U\")\n#define CMD_U 1\n#pragma pop_macro(\"CMD_U\")\n\
                       #ifdef CMD_U\nint s2();\n#endif\n\
                       namespace dep_ns { void k(); }\n";
    let root = wp180_disk_case(
        "wp180-iii-pushpop",
        &[("own/own.h", own), ("dep/dep.h", dep_pushpop), ("main.cpp", main)],
    );
    let (out, ok) =
        wp180_disk_digest(&root, "main.cpp", &[b"-DCMD_D=1", b"-DCMD_U=1", b"-UCMD_U"], |_| {});
    // No skipped inclusion in the group: counted and noted, determinate.
    assert_eq!(cause(&out, ok), None);
    let lm: Vec<(u64, Vec<String>)> =
        out.cmdline_skipped_groups.iter().map(|g| (g.line, g.macros.clone())).collect();
    // Design 180r3 G1: both names are evented. Neither group holds an inclusion, so neither is
    // judged or refused. Line 4 is still counted through Kiln's definition (the pop restores the
    // `-D` definition); line 10 (`-U`, the pair restores "undefined") no longer is: its provenance
    // came only through the deleted stack model (limit (iii): an evented name never reaches the
    // count). clang: line 10's group is skipped here and taken without `-UCMD_U`. P3: counted.
    assert_eq!(lm, vec![(4, vec!["CMD_D".to_owned()])]);

    // 9. Owned header and owned main file reading `-D` -> ZERO cmdline groups!
    let own_cmd = "#pragma once\n#ifndef CMD_OWN\nint skipped_in_own();\n#endif\n\
                   namespace acme { struct T { int v; }; }\n";
    let main_cmd = "#ifndef CMD_OWN\nint skipped_in_main();\n#endif\n\
                    #include \"own/own.h\"\nint u(acme::T* p) { return p->v; }\n";
    let root =
        wp180_disk_case("wp180-iii-owned-only", &[("own/own.h", own_cmd), ("main.cpp", main_cmd)]);
    let (out, ok) = wp180_disk_digest(&root, "main.cpp", &[b"-DCMD_OWN=1"], |_| {});
    assert_eq!(cause(&out, ok), None);
    assert!(
        out.cmdline_skipped_groups.is_empty(),
        "owned must not count: {:?}",
        out.cmdline_skipped_groups
    );

    // 10. Owned header entered on a read-only chain reading `-D` -> counted!
    let mid =
        "#ifndef CMD_CHAIN\nint skipped_on_ro_chain();\n#endif\nnamespace dep_ns { void m(); }\n";
    let dep_chain = "#include \"../own/mid.h\"\nnamespace dep_ns { void k(); }\n";
    let root = wp180_disk_case(
        "wp180-iii-ro-chain",
        &[("own/own.h", own), ("own/mid.h", mid), ("dep/dep.h", dep_chain), ("main.cpp", main)],
    );
    let (out, ok) = wp180_disk_digest(&root, "main.cpp", &[b"-DCMD_CHAIN=1"], |_| {});
    // No skipped inclusion in the group: counted and noted, determinate.
    assert_eq!(cause(&out, ok), None);
    assert_eq!(out.cmdline_skipped_groups.len(), 1);
    assert!(
        String::from_utf8_lossy(&out.cmdline_skipped_groups[0].file).ends_with("own/mid.h"),
        "{:?}",
        out.cmdline_skipped_groups[0]
    );
    assert_eq!(out.cmdline_skipped_groups[0].macros, vec!["CMD_CHAIN"]);

    // 11. Read-only main file reading `-D` -> counted!
    let ro_main =
        "#ifndef CMD_RO_MAIN\n#include \"../own/own.h\"\n#endif\nnamespace dep_ns { void k(); }\n";
    let root =
        wp180_disk_case("wp180-iii-ro-main", &[("own/own.h", own), ("dep/main.cpp", ro_main)]);
    let (out, ok) = wp180_disk_digest(&root, "dep/main.cpp", &[b"-DCMD_RO_MAIN=1"], |_| {});
    // A read-only main file has no owned key to carry the cause: it is a
    // dropped pending cause (section 44), which makes the run not verified.
    assert_eq!(cause(&out, ok), None);
    assert_eq!(
        out.ownership_pending.as_ref().map(|p| p.causes.clone()),
        Some(vec![Cause::Unsupported("kiln/skipped-include-rows")])
    );
    assert_eq!(out.cmdline_skipped_groups.len(), 1);
    assert!(
        String::from_utf8_lossy(&out.cmdline_skipped_groups[0].file).ends_with("dep/main.cpp"),
        "{:?}",
        out.cmdline_skipped_groups[0]
    );
    assert_eq!(out.cmdline_skipped_groups[0].macros, vec!["CMD_RO_MAIN"]);

    // 12. Unguarded read-only header included TWICE in one TU -> 1 merged site with count == 2!
    let dep_twice = "#ifndef CMD_TWICE\nint skipped();\n#endif\n";
    let main_twice = "#include \"own/own.h\"\n#include \"dep/twice.h\"\n#include \"dep/twice.h\"\n\
                      int u(acme::T* p) { return p->v; }\n";
    let root = wp180_disk_case(
        "wp180-iii-twice",
        &[("own/own.h", own), ("dep/twice.h", dep_twice), ("main.cpp", main_twice)],
    );
    let (out, ok) = wp180_disk_digest(&root, "main.cpp", &[b"-DCMD_TWICE=1"], |_| {});
    // No skipped inclusion in the group: counted and noted, determinate.
    assert_eq!(cause(&out, ok), None);
    assert_eq!(out.cmdline_skipped_groups.len(), 1);
    assert_eq!((out.cmdline_skipped_groups[0].line, out.cmdline_skipped_groups[0].count), (1, 2));
    assert_eq!(out.cmdline_skipped_groups[0].macros, vec!["CMD_TWICE"]);
}

/// A case of [`wp216_limit_iii_only_a_group_with_a_skipped_inclusion`]:
/// case directory, the read-only header's groups, command line, the
/// `<order>` cause, command-line groups counted.
type Wp216Case = (&'static str, &'static str, &'static [&'static [u8]], Option<Cause>, u64);

/// WP-216 (D2 narrowed): a read-only skipped group that a command-line
/// `-D` or `-U` governs makes `<order>` indeterminate
/// (`kiln/skipped-include-rows`) only when Kiln's record shows a skipped
/// inclusion directive in it or in a group nested in it; without one it is
/// counted and noted and the unit stays determinate. Each shape is its own
/// read-only header, so each case decides alone.
#[test]
fn wp216_limit_iii_only_a_group_with_a_skipped_inclusion() {
    let iii = Some(Cause::Unsupported("kiln/skipped-include-rows"));
    let cases: &[Wp216Case] = &[
        // `stdint.h` / `assert.h` (LLVM's own `-D`s): no inclusion in the
        // skipped groups -> determinate, both groups counted.
        (
            "wp216-iii-stdint-assert",
            "#ifndef CMD_LIMIT\n#define CMD_LIMIT\n#endif\n\
             #ifdef CMD_NDEBUG\n#define dep_assert(x) ((void)0)\n#else\n\
             extern void dep_fail();\n#define dep_assert(x) dep_fail()\n#endif\n",
            &[b"-DCMD_LIMIT", b"-DCMD_NDEBUG"],
            None,
            2,
        ),
        // The same shape with an `#include` in the skipped group.
        (
            "wp216-iii-include",
            "#ifndef CMD_LIMIT\n#define CMD_LIMIT\n#include \"../own/own.h\"\n#endif\n",
            &[b"-DCMD_LIMIT"],
            iii,
            1,
        ),
        // The inclusion is in a group nested in the skipped one.
        (
            "wp216-iii-nested",
            "#ifndef CMD_N\n#ifdef OTHER\n#if 1\n#include \"../own/own.h\"\n#endif\n#endif\n#endif\n",
            &[b"-DCMD_N"],
            iii,
            1,
        ),
        // `#embed` is an inclusion directive too.
        (
            "wp216-iii-embed",
            "#ifndef CMD_E\nconst char blob[] = {\n#embed \"data.bin\"\n};\n#endif\n",
            &[b"-DCMD_E"],
            iii,
            1,
        ),
        // The skipped branch is the `#else` of a `-D` condition.
        (
            "wp216-iii-else",
            "#ifdef CMD_S\nint on();\n#else\n#include \"../own/own.h\"\n#endif\n",
            &[b"-DCMD_S"],
            iii,
            1,
        ),
        // The skipped branch is an `#elif` after a taken `-D` branch.
        (
            "wp216-iii-elif",
            "#if defined(CMD_F)\nint on();\n#elif 1\n#include \"../own/own.h\"\n#endif\n",
            &[b"-DCMD_F"],
            iii,
            1,
        ),
        // The inclusion is in the taken branch; the skipped `#else` holds none.
        (
            "wp216-iii-taken-include",
            "#ifdef CMD_T\n#include \"../own/own.h\"\n#else\nint off();\n#endif\n",
            &[b"-DCMD_T"],
            None,
            1,
        ),
        // A `-U` that ended a `-D`, with and without an inclusion.
        (
            "wp216-iii-u-include",
            "#ifdef CMD_U\n#include \"../own/own.h\"\n#endif\n",
            &[b"-DCMD_U", b"-UCMD_U"],
            iii,
            1,
        ),
        (
            "wp216-iii-u-plain",
            "#ifdef CMD_U\nint on();\n#endif\n",
            &[b"-DCMD_U", b"-UCMD_U"],
            None,
            1,
        ),
        // A `-U` of a name never defined is no command-line read (main's
        // N-F1, `f11`): neither counted nor indeterminate, inclusion or not.
        (
            "wp216-iii-u-never-defined",
            "#ifdef CMD_U\n#include \"../own/own.h\"\n#endif\n",
            &[b"-UCMD_U"],
            None,
            0,
        ),
    ];
    wp216_run_cases(cases);
}

/// Runs [`Wp216Case`]s: each read-only `dep/dep.h` (with a declaration
/// appended) is included after the owned `own/own.h` by an owned main file.
fn wp216_run_cases(cases: &[Wp216Case]) {
    let cause = |o: &Output, ok| o.causes.iter().find(|(k, _)| *k == ok).map(|(_, c)| *c);
    let own = "#pragma once\nnamespace acme { struct T { int v; }; }\n";
    let main =
        "#include \"own/own.h\"\n#include \"dep/dep.h\"\nint u(acme::T* p) { return p->v; }\n";
    let tail = "namespace dep_ns { void k(); }\n";
    for &(name, dep, args, want, groups) in cases {
        let dep = format!("{dep}{tail}");
        let root = wp180_disk_case(
            name,
            &[("own/own.h", own), ("dep/dep.h", dep.as_str()), ("main.cpp", main)],
        );
        let (out, ok) = wp180_disk_digest(&root, "main.cpp", args, |_| {});
        assert_eq!(cause(&out, ok), want, "{name}: {:?}", out.causes);
        let counted: u64 = out.cmdline_skipped_groups.iter().map(|g| g.count).sum();
        assert_eq!(counted, groups, "{name}: {:?}", out.cmdline_skipped_groups);
    }
}

/// A case of [`wp216_r3_limit_iii_predefines`] and its kin: case
/// directory, the read-only header's groups, command line, the `<order>`
/// cause, command-line groups counted, and predefine-only skipped
/// inclusions counted (`Output::predefine_skipped_includes`).
type Wp216PredefCase =
    (&'static str, &'static str, &'static [&'static [u8]], Option<Cause>, u64, u64);

/// Runs [`Wp216PredefCase`]s as [`wp216_run_cases`] does, also checking the
/// predefine counter.
fn wp216_run_predef_cases(cases: &[Wp216PredefCase]) {
    let own = "#pragma once\nnamespace acme { struct T { int v; }; }\n";
    let main =
        "#include \"own/own.h\"\n#include \"dep/dep.h\"\nint u(acme::T* p) { return p->v; }\n";
    let tail = "namespace dep_ns { void k(); }\n";
    for &(name, dep, args, want, groups, predef) in cases {
        let dep = format!("{dep}{tail}");
        let root = wp180_disk_case(
            name,
            &[("own/own.h", own), ("dep/dep.h", dep.as_str()), ("main.cpp", main)],
        );
        let (out, ok) = wp180_disk_digest(&root, "main.cpp", args, |_| {});
        let cause = out.causes.iter().find(|(k, _)| *k == ok).map(|(_, c)| *c);
        assert_eq!(cause, want, "{name}: {:?}", out.causes);
        let counted: u64 = out.cmdline_skipped_groups.iter().map(|g| g.count).sum();
        assert_eq!(counted, groups, "{name}: {:?}", out.cmdline_skipped_groups);
        assert_eq!(out.predefine_skipped_includes, predef, "{name}");
    }
}

/// WP-216 round 3, SF-1 (review probe `zz216-predefine`), as ruled in
/// round 4 (operator option B, ledger row 86): limit (iii)'s channel
/// includes the compiler's predefines. A read-only skipped group whose
/// condition, or an earlier branch, read a definition Kiln records as a
/// predefine (`DefSource::Predefined`), read no command-line `-D` or `-U`,
/// and holds a skipped inclusion is **counted** in
/// `predefine_skipped_includes`. The baseline verdict and lower bound
/// remain in force for predefine-only groups in WP-431.
/// One that also read a `-D` stays indeterminate (round 3's answer).
/// Without an inclusion it changes nothing, and it is never counted in
/// section 47 (the counter is the command line's). A name no definition
/// binds (`_MSC_VER` here) is not a predefine read: Kiln cannot say which
/// names another compiler would predefine (`spec/verify.md` §2.1 (iii)).
#[test]
fn wp216_r3_limit_iii_predefines() {
    let iii = Some(Cause::Unsupported("kiln/skipped-include-rows"));
    let cases: &[Wp216PredefCase] = &[
        (
            "wp216-r3-predef-include",
            "#ifndef __clang__\n#include \"../own/own.h\"\n#endif\n",
            &[],
            None,
            0,
            1,
        ),
        ("wp216-r3-predef-plain", "#ifndef __clang__\nint off();\n#endif\n", &[], None, 0, 0),
        (
            "wp216-r3-predef-else",
            "#ifdef __clang__\nint on();\n#else\n#include \"../own/own.h\"\n#endif\n",
            &[],
            None,
            0,
            1,
        ),
        // Only an `#elif` reads the predefine: the `#else` inherits it
        // from that earlier branch, not from the opener (mutant P4).
        (
            "wp216-r3-predef-elif-else",
            "#if 0\n#elif defined __clang__\nint on();\n#else\n#include \"../own/own.h\"\n#endif\n",
            &[],
            None,
            0,
            1,
        ),
        (
            "wp216-r3-predef-value",
            "#if __cplusplus < 201103L\n#if 1\n#include \"../own/own.h\"\n#endif\n#endif\n",
            &[],
            None,
            0,
            1,
        ),
        (
            "wp216-r3-predef-taken-include",
            "#ifdef __clang__\n#include \"../own/own.h\"\n#else\nint off();\n#endif\n",
            &[],
            None,
            0,
            0,
        ),
        (
            "wp216-r3-unbound-name",
            "#ifdef _MSC_VER\n#include \"../own/own.h\"\n#endif\n",
            &[],
            None,
            0,
            0,
        ),
        (
            "wp216-r3-predef-and-cmd-plain",
            "#if !defined(__clang__) || !defined(CMD_X)\nint never();\n#endif\n",
            &[b"-DCMD_X"],
            None,
            1,
            0,
        ),
        // A `-D` with a predefine stays refused (round 4: not counted as a
        // predefine-only group).
        (
            "wp216-r4-predef-and-cmd-include",
            "#if !defined(__clang__) || !defined(CMD_X)\n#include \"../own/own.h\"\n#endif\n",
            &[b"-DCMD_X"],
            iii,
            1,
            0,
        ),
        // Two predefine-only groups with an inclusion: each is counted.
        (
            "wp216-r4-predef-two",
            "#ifndef __clang__\n#include \"../own/own.h\"\n#endif\n\
             #if __cplusplus < 201103L\n#include \"../own/own.h\"\n#endif\n",
            &[],
            None,
            0,
            2,
        ),
    ];
    wp216_run_predef_cases(cases);
}

/// libstdc++'s and glibc's `#if __cplusplus < 201103L` + `#include` shape
/// (`<cstdint>`, `<type_traits>`, `<atomic>`, `<array>`: `#include
/// <bits/c++0x_warning.h>`), with the skipped inclusion naming a read-only
/// header that exists, an owned header, and no file at all.
const WP216_R4_CXX11_SHAPES: &[(&str, &str)] = &[
    ("wp216-r4-cxx11-read-only", "#if __cplusplus < 201103L\n#include \"warn.h\"\n#else\n"),
    ("wp216-r4-cxx11-owned", "#if __cplusplus < 201103L\n#include \"../own/own.h\"\n#else\n"),
    ("wp216-r4-cxx11-not-found", "#if __cplusplus < 201103L\n#include \"no-such.h\"\n#else\n"),
];

/// One [`WP216_R4_CXX11_SHAPES`] case: the `<order>` cause, the predefine
/// count and whether `acme::T` is `made`.
fn wp216_r4_cxx11(name: &str, head: &str) -> (scratch::Scratch, (Option<Cause>, u64, bool)) {
    let own = "#pragma once\nnamespace acme { struct T { int v; }; }\n";
    let main =
        "#include \"own/own.h\"\n#include \"dep/dep.h\"\nint u(acme::T* p) { return p->v; }\n";
    let dep = format!("{head}namespace dep_ns {{ void k(); }}\n#endif\n");
    let root = wp180_disk_case(
        name,
        &[
            ("own/own.h", own),
            ("dep/warn.h", "#error \"C++11 required\"\n"),
            ("dep/dep.h", dep.as_str()),
            ("main.cpp", main),
        ],
    );
    let (out, ok) = wp180_disk_digest(&root, "main.cpp", &[], |_| {});
    assert!(out.cmdline_skipped_groups.is_empty(), "{name}: {:?}", out.cmdline_skipped_groups);
    let cause = out.causes.iter().find(|(k, _)| *k == ok).map(|(_, c)| *c);
    (root, (cause, out.predefine_skipped_includes, out.made.iter().any(|m| m.name == "acme::T")))
}

/// KNOWN LIMIT, pinned (WP-216 round 4, operator option B; ledger row 86;
/// `spec/verify.md` §2.1 (iii)): a read-only skipped group whose only
/// configuration input is a compiler predefine and that holds a skipped
/// inclusion is counted in `verify.ownership.predefine_skipped_includes`,
/// a lower bound, and does not make `<order>` indeterminate, whatever the
/// skipped `#include` names. WP-431 preserves that baseline even when
/// Kiln can supply a target. So the owned and the not-found targets get the read-only target's
/// answer, which is wrong for them: `acme::T` is `made` with a
/// Verified-capable verdict where an older-standard build of the
/// dependency includes owned code (or fails). Broader predefine
/// adjudication waits for Kiln WP-5182 and WP-5183.
#[test]
fn known_limit_wp216_r4_predefine_skipped_include_counted() {
    for &(name, head) in WP216_R4_CXX11_SHAPES {
        let (_scratch, result) = wp216_r4_cxx11(name, head);
        assert_eq!(result, (None, 1, true), "{name}");
    }
}

/// The exact answer for the remaining predefine check (ledger row 86): a group whose inclusion finds a read-only
/// header that matters to nothing is determinate; one that finds an owned
/// header, or finds nothing, makes `<order>` indeterminate.
#[test]
#[ignore = "predefine check waits for Kiln WP-5182 and WP-5183"]
fn wp216_r4_predefine_skipped_include_exact() {
    let iii = Some(Cause::Unsupported("kiln/skipped-include-rows"));
    let want = [None, iii, iii];
    for (&(name, head), want) in WP216_R4_CXX11_SHAPES.iter().zip(want) {
        let (_scratch, result) = wp216_r4_cxx11(name, head);
        assert_eq!(result.0, want, "{name}");
    }
}

/// Targets from Kiln WP-3865, including the two unopened wrappers from
/// WP-431 review F1 and the tainted and rebuilt reaches from F2.
const WP431_SKIPPED_TARGETS: &[(&str, &str, bool)] = &[
    ("opened-read-only", "#include \"warn.h\"\n", true),
    ("unopened-read-only", "#include \"warn.h\"\n", false),
    ("unopened-wrapper", "#include \"wrap.h\"\n", false),
    ("unopened-wrapper-chain", "#include \"outer.h\"\n", false),
    ("owned", "#include \"../own/unentered.h\"\n", false),
    ("tainted", "#include \"../own/tainted.h\"\n", false),
    ("not-found", "#include \"no-such.h\"\n", false),
    ("computed", "#include TARGET\n", false),
    ("rebuilt", "#include \"generated.h\"\n", false),
    ("hard-link", "#include \"../own/alias.h\"\n", false),
    ("ordering-relevant", "#include \"ordering.h\"\n", false),
    ("reaches-rebuilt", "#include \"rebuilt-wrapper.h\"\n", false),
    ("nested-unresolved", "#include \"warn.h\"\n#if 1\n#include TARGET\n#endif\n", false),
    ("nested-missing", "#if 1\n#include \"no-such.h\"\n#endif\n", false),
    (
        "nested-mixed",
        "#include \"warn.h\"\n#if 1\n#include \"../own/unentered.h\"\n#endif\n",
        false,
    ),
];

fn wp431_check_skipped_targets(channel: &str, condition: &str, args: &[&[u8]]) {
    let own = "#pragma once\nnamespace acme { struct T { int v; }; }\n";
    for &(target, includes, determinate) in WP431_SKIPPED_TARGETS {
        let name = format!("wp431-{channel}-{target}");
        // Enter the live controls first, so Kiln records their inclusion
        // chains. The tainted target is then skipped from a read-only site.
        let first = match target {
            "opened-read-only" => "#include \"dep/warn.h\"\n",
            "ordering-relevant" => "#include \"dep/ordering.h\"\n",
            "reaches-rebuilt" => "#include \"dep/rebuilt-wrapper.h\"\n",
            "tainted" => "#include \"own/tainted.h\"\n#include \"dep/taint-source.h\"\n",
            "hard-link" => "#include \"dep/alias.h\"\n",
            _ => "",
        };
        let main = format!("{first}#include \"own/own.h\"\n#include \"dep/dep.h\"\n");
        let dep = format!("#define TARGET \"warn.h\"\n#if {condition}\n{includes}#endif\n");
        let root = wp180_disk_case(
            &name,
            &[
                ("own/own.h", own),
                ("own/child.h", "namespace acme { void other(); }\n"),
                ("own/unentered.h", "namespace acme { void moved(); }\n"),
                ("own/tainted.h", "#pragma once\nnamespace acme { struct Tainted {}; }\n"),
                ("dep/taint-source.h", "#include \"../own/tainted.h\"\n"),
                ("dep/warn.h", "namespace dep_ns { void warning(); }\n"),
                ("dep/wrap.h", "#include \"../own/unentered.h\"\n"),
                ("dep/outer.h", "#include \"wrap.h\"\n"),
                ("dep/generated.h", "namespace dep_ns { void generated(); }\n"),
                ("dep/rebuilt-wrapper.h", "#include \"generated.h\"\n"),
                ("dep/alias.h", "void aliased();\n"),
                ("dep/ordering.h", "#include \"../own/child.h\"\n"),
                ("dep/dep.h", dep.as_str()),
                ("main.cpp", main.as_str()),
            ],
        );
        if target == "hard-link" {
            std::fs::hard_link(root.join("dep/alias.h"), root.join("own/alias.h")).unwrap();
        }
        let (shard, out, ok) =
            wp180_disk_shard_edited(&root, "main.cpp", args, &["dep/generated.h"], |_, _| {});
        let out = out.expect("ok parse");
        let inputs = shard.inputs.as_ref().expect("inputs");
        let entered = |suffix: &[u8]| inputs.iter().any(|f| f.path.ends_with(suffix));
        assert_eq!(entered(b"/warn.h"), target == "opened-read-only", "{name}");
        assert_eq!(entered(b"/generated.h"), target == "reaches-rebuilt", "{name}");
        for suffix in [b"/unentered.h".as_slice(), b"/wrap.h", b"/outer.h"] {
            assert!(!entered(suffix), "{name}: probe targets are outside the inputs");
        }
        if target == "tainted" {
            assert!(entered(b"/tainted.h"), "{name}");
            assert!(!out.made.iter().any(|m| m.name == "acme::Tainted"), "{name}");
        }
        let cause = out.causes.iter().find(|(k, _)| *k == ok).map(|(_, c)| *c);
        let cmdline = !args.is_empty();
        let want =
            (cmdline && !determinate).then_some(Cause::Unsupported("kiln/skipped-include-rows"));
        assert_eq!(cause, want, "{name}: {:?}", out.causes);
        assert_eq!(out.predefine_skipped_includes, u64::from(!cmdline), "{name}");
        assert_eq!(out.cmdline_skipped_groups.len(), usize::from(cmdline), "{name}");
    }
}

/// libstdc++'s C++11 warning header shape.
#[test]
fn wp431_predefine_skipped_targets_keep_baseline_policy() {
    wp431_check_skipped_targets("predefine", "__cplusplus < 201103L", &[]);
}

#[test]
fn wp431_command_line_skipped_include_exact() {
    wp431_check_skipped_targets("command-line", "!defined(SKIP_IT)", &[b"-DSKIP_IT"]);
}

/// Provenance carried in by the live include does not by itself govern a
/// skipped group. Direct, earlier-branch and definition-ending reads
/// remain visible when their bit is also present on the live include.
#[test]
fn wp431_ambient_provenance_preserves_actual_reads() {
    let iii = Some(Cause::Unsupported("kiln/skipped-include-rows"));
    let cases: &[_] = &[
        (
            "unbound",
            "__cplusplus >= 201103L",
            "#ifdef NOT_BOUND\n#include \"absent.h\"\n#endif\n",
            &[][..],
            None,
        ),
        (
            "local-predefine",
            "__cplusplus >= 201103L",
            "#ifdef __clang__\n#else\n#include \"absent.h\"\n#endif\n",
            &[][..],
            None,
        ),
        (
            "local-command-line",
            "defined(AMBIENT)",
            "#if !defined(LOCAL)\n#elif 1\n#else\n#include \"absent.h\"\n#endif\n",
            &[b"-DAMBIENT".as_slice(), b"-DLOCAL"][..],
            iii,
        ),
        (
            "local-undefine",
            "defined(AMBIENT)",
            "#ifdef LOCAL\n#include \"absent.h\"\n#endif\n",
            &[b"-DAMBIENT".as_slice(), b"-DLOCAL", b"-ULOCAL"][..],
            iii,
        ),
    ];
    for &(case, outer, inner, args, expected) in cases {
        let name = format!("wp431-ambient-{case}");
        let main = format!(
            "#if {outer}\n#include \"dep/dep.h\"\n#endif\nnamespace acme {{ void moved(); }}\n"
        );
        let root = wp180_disk_case(&name, &[("main.cpp", &main), ("dep/dep.h", inner)]);
        let (out, order) = wp180_disk_digest(&root, "main.cpp", args, |_| {});
        let actual = out.causes.iter().find(|(k, _)| *k == order).map(|(_, c)| *c);
        assert_eq!(actual, expected, "{name}: {:?}", out.causes);
        assert_eq!(out.predefine_skipped_includes, u64::from(case == "local-predefine"), "{name}");
    }
}

/// The GNU include stack can give Kiln's `stddef.h` ambient `PREDEFINE`
/// provenance. Its `__MVS__`/`__has_include_next` branch is source-driven.
#[test]
fn wp431_native_include_query_does_not_inherit_configuration() {
    let root = wp180_disk_case(
        "wp431-native-include-query",
        &[(
            "main.cpp",
            "#include <cstdlib>\n#include <cstdarg>\nnamespace acme { void moved(); }\n",
        )],
    );
    let (out, order) = wp180_disk_digest(&root, "main.cpp", &[], |_| {});
    assert!(
        !out.causes
            .iter()
            .any(|(k, c)| *k == order && *c == Cause::Unsupported("kiln/skipped-include-rows")),
        "{:?}",
        out.causes
    );
}

/// Kiln records `CMDLINE` for this read and for the live include that
/// entered the file. The condition read is undefined, so its row has
/// no definition provenance and section 47 cannot recover a root name
/// from the inactive define. A local conditional provenance field would
/// distinguish it from ambient-only provenance and make the group pending.
#[test]
fn known_limit_wp431_undefined_read_shares_ambient_provenance() {
    let main = "#ifdef AMBIENT\n#include \"dep/dep.h\"\n#endif\nnamespace acme { void moved(); }\n";
    let dep = concat!(
        "#ifndef LOCAL\n#define ENABLE 1\n#endif\n",
        "#ifdef ENABLE\n#include \"../own/feature.h\"\n#endif\n",
    );
    let root = wp180_disk_case(
        "wp431-undefined-ambient",
        &[("main.cpp", main), ("dep/dep.h", dep), ("own/feature.h", "void feature();\n")],
    );
    let (out, order) = wp180_disk_digest(&root, "main.cpp", &[b"-DAMBIENT", b"-DLOCAL"], |inc| {
        let group = inc
            .rows
            .iter()
            .flat_map(|row| &row.skipped_conds)
            .find(|c| c.has_skipped_inc)
            .expect("the ENABLE group holds the skipped include");
        assert_ne!(group.cond, slip_kiln::inclusions::NO_COND);
    });
    assert!(
        !out.causes
            .iter()
            .any(|(k, c)| *k == order && *c == Cause::Unsupported("kiln/skipped-include-rows")),
        "update this expectation when Kiln reports local conditional provenance: {:?}",
        out.causes
    );
    let (shard, _, _) = wp180_disk_shard_edited(&root, "main.cpp", &[b"-DAMBIENT"], &[], |_, _| {});
    assert!(
        shard
            .inputs
            .expect("counterfactual parses")
            .iter()
            .any(|f| f.path.ends_with(b"/feature.h"))
    );
}

/// GCC 14's cstdint shape. The baseline verdict survives an absent target
/// in a condition with a matching include query (Kiln WP-5183).
#[test]
fn wp431_guarded_missing_predefine_include_keeps_baseline() {
    let root = wp180_disk_case(
        "wp431-guarded-missing",
        &[
            ("main.cpp", "#include \"dep/dep.h\"\nnamespace acme { void moved(); }\n"),
            (
                "dep/dep.h",
                concat!(
                    "#define LIB_HOSTED __STDC_HOSTED__\n",
                    "#if !LIB_HOSTED && __has_include(<optional-freestanding.h>)\n",
                    "#include <optional-freestanding.h>\n#endif\n",
                ),
            ),
        ],
    );
    let (out, order) = wp180_disk_digest(&root, "main.cpp", &[], |_| {});
    assert!(
        !out.causes
            .iter()
            .any(|(k, c)| *k == order && *c == Cause::Unsupported("kiln/skipped-include-rows")),
        "{:?}",
        out.causes
    );
}

/// WP-216 round 4, the bug class "a configuration input classified into
/// the wrong bucket (command line vs predefine vs unbound)": each variant
/// is a read-only `dep/dep.h` group holding an `#include` of the owned
/// header, with the answer it gets (cause, command-line groups counted,
/// predefine-only skipped inclusions counted).
#[allow(clippy::too_many_lines, reason = "a table of 15 variants, one per bucket shape")]
#[test]
fn wp216_r4_configuration_input_buckets() {
    let iii = Some(Cause::Unsupported("kiln/skipped-include-rows"));
    let cases: &[Wp216PredefCase] = &[
        // A predefine redefined by `-D`: the binding read is the command
        // line's, so the group is a command-line group.
        (
            "wp216-r4-b-redefined-by-d",
            "#if __cplusplus >= 201103L\n#include \"../own/own.h\"\n#endif\n",
            &[b"-D__cplusplus=199711L"],
            iii,
            1,
            0,
        ),
        // A predefine ended by `-U`: a command-line `-U` that ended a
        // definition.
        (
            "wp216-r4-b-ended-by-u",
            "#ifdef __clang__\n#include \"../own/own.h\"\n#endif\n",
            &[b"-U__clang__"],
            iii,
            1,
            0,
        ),
        // A `#define` in a taken group derived from a predefine: the
        // predefine bit is a direct read, so the inclusion's group is
        // neither counted nor indeterminate (an under-count of the lower
        // bound; ledger row 86).
        (
            "wp216-r4-b-derived-from-predefine",
            "#if __cplusplus >= 201103L\n#define DEP_HAS11 1\n#endif\n\
             #ifndef DEP_HAS11\n#include \"../own/own.h\"\n#endif\n",
            &[],
            None,
            0,
            0,
        ),
        // The same with a `-D` in the governing group: a derived
        // command-line read (main's SF-F1), so indeterminate.
        (
            "wp216-r4-b-derived-from-predefine-and-d",
            "#if __cplusplus >= 201103L && defined(CMD_X)\n#define DEP_HAS11 1\n#endif\n\
             #ifndef DEP_HAS11\n#include \"../own/own.h\"\n#endif\n",
            &[b"-DCMD_X"],
            iii,
            1,
            0,
        ),
        // `__has_include`, `__has_feature`: operators, not macro reads.
        (
            "wp216-r4-b-has-include",
            "#if __has_include(\"no-such.h\")\n#include \"../own/own.h\"\n#endif\n",
            &[],
            None,
            0,
            0,
        ),
        (
            "wp216-r4-b-has-feature",
            "#if !__has_feature(cxx_rtti)\n#include \"../own/own.h\"\n#endif\n",
            &[],
            None,
            0,
            0,
        ),
        // `defined(__GNUC__)`: a predefine read.
        (
            "wp216-r4-b-defined-gnuc",
            "#if !defined(__GNUC__)\n#include \"../own/own.h\"\n#endif\n",
            &[],
            None,
            0,
            1,
        ),
        // An unbound name with a predefine: the predefine counts.
        (
            "wp216-r4-b-unbound-or-predefine",
            "#if defined(_MSC_VER) || __cplusplus < 201103L\n#include \"../own/own.h\"\n#endif\n",
            &[],
            None,
            0,
            1,
        ),
        // A predefine reached through a file's macro.
        (
            "wp216-r4-b-alias",
            "#define DEP_CXX __cplusplus\n#if DEP_CXX < 201103L\n#include \"../own/own.h\"\n#endif\n",
            &[],
            None,
            0,
            1,
        ),
        // Nested: a predefine group inside a taken `-D` group is judged
        // on its own reads (N-F3).
        (
            "wp216-r4-b-nested-predef-in-taken-d",
            "#ifdef CMD_X\n#if __cplusplus < 201103L\n#include \"../own/own.h\"\n#endif\n#endif\n",
            &[b"-DCMD_X"],
            None,
            0,
            1,
        ),
        // Nested: a `-D` group inside a taken predefine group.
        (
            "wp216-r4-b-nested-d-in-taken-predef",
            "#if __cplusplus >= 201103L\n#ifndef CMD_X\n#include \"../own/own.h\"\n#endif\n#endif\n",
            &[b"-DCMD_X"],
            iii,
            1,
            0,
        ),
        // Nested: a `-D`-skipped group holding a predefine group.
        (
            "wp216-r4-b-nested-predef-in-skipped-d",
            "#ifndef CMD_X\n#if __cplusplus < 201103L\n#include \"../own/own.h\"\n#endif\n#endif\n",
            &[b"-DCMD_X"],
            iii,
            1,
            0,
        ),
        // Nested: a predefine-skipped group holding a `-D` group (dead,
        // not read).
        (
            "wp216-r4-b-nested-d-in-skipped-predef",
            "#if __cplusplus < 201103L\n#ifdef CMD_X\n#include \"../own/own.h\"\n#endif\n#endif\n",
            &[b"-DCMD_X"],
            None,
            0,
            1,
        ),
        // An `#elif` chain: a taken `-D` branch, then a predefine `#elif`.
        (
            "wp216-r4-b-elif-d-then-predef",
            "#ifdef CMD_X\nint x();\n#elif __cplusplus < 201103L\nint old();\n#else\n\
             #include \"../own/own.h\"\n#endif\n",
            &[b"-DCMD_X"],
            iii,
            2,
            0,
        ),
        // An unbound opener, then a predefine `#elif`, a skipped `#else`.
        (
            "wp216-r4-b-elif-unbound-then-predef",
            "#if defined(CMD_X)\nint x();\n#elif __cplusplus >= 201103L\nint new_();\n#else\n\
             #include \"../own/own.h\"\n#endif\n",
            &[],
            None,
            0,
            1,
        ),
    ];
    wp216_run_predef_cases(cases);
}

/// A WP-216 round 5 case: a read-only `dep/dep.h` (followed by a
/// declaration) that `main.cpp` includes after the owned `own/own.h`.
struct Wp216R5Case {
    /// The case directory.
    name: &'static str,
    /// Files besides `own/own.h`, `dep/dep.h` and `main.cpp`.
    extra: &'static [(&'static str, &'static str)],
    /// Owned text at the top of `main.cpp`, before its inclusions.
    main_head: &'static str,
    /// The read-only header's groups.
    dep: &'static str,
    /// The command line; `{root}` stands for the case directory's real path
    /// (for `-include`).
    args: &'static [&'static [u8]],
}

/// [`Wp216R5Case`]'s answer: the `<order>` cause, the command-line groups
/// counted (section 47) and the predefine-only skipped inclusions counted
/// (`Output::predefine_skipped_includes`).
fn wp216_r5_answer(c: &Wp216R5Case) -> (scratch::Scratch, (Option<Cause>, u64, u64)) {
    let own = "#pragma once\nnamespace acme { struct T { int v; }; }\n";
    let main = format!(
        "{}#include \"own/own.h\"\n#include \"dep/dep.h\"\nint u(acme::T* p) {{ return p->v; }}\n",
        c.main_head
    );
    let dep = format!("{}namespace dep_ns {{ void k(); }}\n", c.dep);
    let mut files =
        vec![("own/own.h", own), ("dep/dep.h", dep.as_str()), ("main.cpp", main.as_str())];
    files.extend_from_slice(c.extra);
    let root = wp180_disk_case(c.name, &files);
    let real = std::fs::canonicalize(&root).unwrap();
    let real = real.to_string_lossy();
    let args: Vec<Vec<u8>> = c
        .args
        .iter()
        .map(|a| String::from_utf8_lossy(a).replace("{root}", &real).into_bytes())
        .collect();
    let args: Vec<&[u8]> = args.iter().map(Vec::as_slice).collect();
    let (out, ok) = wp180_disk_digest(&root, "main.cpp", &args, |_| {});
    let cause = out.causes.iter().find(|(k, _)| *k == ok).map(|(_, c)| *c);
    let counted: u64 = out.cmdline_skipped_groups.iter().map(|g| g.count).sum();
    (root, (cause, counted, out.predefine_skipped_includes))
}

/// KNOWN LIMIT, pinned (WP-216 round 5, re-check SF-1, probes `rv-l1-ro`
/// and `rv-owned-skipped-def`; ledger row 86; `spec/verify.md` §2.1 (iii)
/// L1, §7.2): a `-D` that reaches a group only through **absence** (L1: it
/// made this observer skip the `#define` or `#undef` the group reads, and
/// Kiln records no macro directive in a skipped group) is not seen, so a
/// group whose only other input is a predefine is counted as
/// predefine-only, not made indeterminate. The verdict is `main`'s and the
/// documented L1 fail-open; only the bucket's label is wrong.
///
/// clang 19 proof (`.build/review-216-r4/clang/l1ro`, `clang++ -std=c++20
/// -fsyntax-only -H main.cpp`): without `-DCMD_X`, `dep/dep.h` enters
/// `own/own.h`; with it, it does not. The standard is the same, so the
/// `-D` alone decides the counted group.
///
/// The exact answer (indeterminate, `kiln/skipped-include-rows`, and not
/// counted as predefine-only) needs Kiln to record the macro directives of
/// a skipped group (KR15's token-level content of a skipped group; WP-3728
/// records only the inclusion family; Kiln WP-3970). When it does, this test fails:
/// move the cases to indeterminate.
#[test]
fn known_limit_wp216_r5_l1_absence_counted_as_predefine() {
    let cases = [
        // The re-check's repro: the `-D` skips a read-only `#define`.
        (
            Wp216R5Case {
                name: "wp216-r5-l1-ro",
                extra: &[],
                main_head: "",
                dep: "#ifndef CMD_X\n#define DEP_CFG 1\n#endif\n\
                      #if !defined(DEP_CFG) && __cplusplus >= 201103L\nint z();\n\
                      #else\n#include \"../own/own.h\"\n#endif\n",
                args: &[b"-DCMD_X"],
            },
            (None, 1, 1),
        ),
        // The `-D` skips a read-only `#undef` of an unconditional definition.
        (
            Wp216R5Case {
                name: "wp216-r5-l1-ro-undef",
                extra: &[],
                main_head: "",
                dep: "#define DEP_CFG 1\n#ifndef CMD_X\n#undef DEP_CFG\n#endif\n\
                      #if defined(DEP_CFG) && __cplusplus >= 201103L\nint z();\n\
                      #else\n#include \"../own/own.h\"\n#endif\n",
                args: &[b"-DCMD_X"],
            },
            (None, 1, 1),
        ),
        // The skipped `#define` is owned (`rv-owned-skipped-def`): an owned
        // group is not visited, so no command-line group is counted.
        (
            Wp216R5Case {
                name: "wp216-r5-l1-owned",
                extra: &[],
                main_head: "#ifndef CMD_X\n#define OWN_CFG 1\n#endif\n",
                dep: "#if !defined(OWN_CFG) && __cplusplus >= 201103L\nint z();\n\
                      #else\n#include \"../own/own.h\"\n#endif\n",
                args: &[b"-DCMD_X"],
            },
            (None, 0, 1),
        ),
    ];
    for (case, want) in &cases {
        let (_scratch, answer) = wp216_r5_answer(case);
        assert_eq!(answer, *want, "{}", case.name);
    }
}

/// KNOWN LIMIT, partially cleared (WP-216 round 5, re-check SF-2, probes
/// `rv-gnu-*`; ledger row 86; `spec/verify.md` §2.1 (iii)): clang and Kiln
/// predefine `_GNU_SOURCE` in C++ on Linux (Kiln's
/// `resource/predefines/*-linux-gnu.c++*.txt`), so `-D_GNU_SOURCE` only
/// repeats a predefine and changes nothing: clang 19 preprocesses each
/// case's `dep/dep.h`, and `<cstdio>`, `<cwchar>`, `<cstddef>`,
/// `<pthread.h>`, byte for byte the same with and without it (`clang++
/// -std=c++17 -E`; `.build/impl-216-r5/clang/g`, `-H` enters no
/// `own/own.h` either way).
///
/// Since Kiln WP-3963 (`761ca8639`, pin `ad39b2f43`), an identical `-D`
/// redefinition of an active predefine keeps `DefSource::Predefined`:
/// - `rv-gnu-d` and `rv-hosted-d` now match `rv-gnu-pre` at `(None, 0, 1)`;
/// - `rv-gnu-derived-d` now matches `rv-gnu-derived-pre` at `(None, 0, 0)`
///   (clearing the 139 C++ LLVM `lib/Support` observers whose `-D_GNU_SOURCE`
///   repeated a predefine).
///
/// Transitive `Provenance` is now recorded by Kiln WP-3963/WP-3971; reading
/// it in the follow-up package (ledger row 86) will move both derived cases
/// (`rv-gnu-derived-d` and `rv-gnu-derived-pre`) to `(None, 0, 1)`.
#[test]
fn known_limit_wp216_r5_gnu_source_repeats_a_predefine() {
    const DIRECT: &str = "#ifndef _GNU_SOURCE\n#include \"../own/own.h\"\n#endif\n";
    const CFG: &[(&str, &str)] = &[("dep/cfg.h", "#ifdef _GNU_SOURCE\n#define DEP_G 1\n#endif\n")];
    const DERIVED: &str = "#include \"cfg.h\"\n#ifndef DEP_G\n#include \"../own/own.h\"\n#endif\n";
    let gnu: &[&[u8]] = &[b"-D_GNU_SOURCE"];
    let cases = [
        (
            Wp216R5Case {
                name: "wp216-r5-gnu-d",
                extra: &[],
                main_head: "",
                dep: DIRECT,
                args: gnu,
            },
            (None, 0, 1),
        ),
        (
            Wp216R5Case {
                name: "wp216-r5-gnu-pre",
                extra: &[],
                main_head: "",
                dep: DIRECT,
                args: &[],
            },
            (None, 0, 1),
        ),
        (
            Wp216R5Case {
                name: "wp216-r5-gnu-derived-d",
                extra: CFG,
                main_head: "",
                dep: DERIVED,
                args: gnu,
            },
            (None, 0, 0),
        ),
        (
            Wp216R5Case {
                name: "wp216-r5-gnu-derived-pre",
                extra: CFG,
                main_head: "",
                dep: DERIVED,
                args: &[],
            },
            (None, 0, 0),
        ),
        // The same class with another predefine (`rv-d-same-value`).
        (
            Wp216R5Case {
                name: "wp216-r5-hosted-d",
                extra: &[],
                main_head: "",
                dep: "#if __STDC_HOSTED__ == 0\n#include \"../own/own.h\"\n#endif\n",
                args: &[b"-D__STDC_HOSTED__=1"],
            },
            (None, 0, 1),
        ),
    ];
    for (case, want) in &cases {
        let (_scratch, answer) = wp216_r5_answer(case);
        assert_eq!(answer, *want, "{}", case.name);
    }
}

/// WP-216 round 5, re-check SF-3 (probes `rv-optimize`, `rv-noexcept`;
/// `spec/verify.md` §2.1 (iii), §7.2): the predefine counter is not only
/// about another standard or compiler. A predefine a flag binds is a
/// predefine read like any other, so a group a different flag set would
/// enter is counted: clang 19 enters `own/own.h` through `#ifndef
/// __OPTIMIZE__` at `-O0` and not at `-O2`, and through `#if
/// __cpp_exceptions` under `-fexceptions` and not under `-fno-exceptions`
/// (`.build/impl-216-r5/clang/f`, `e`; `-dM -E` binds `__OPTIMIZE__`,
/// `__cpp_exceptions`, `__GXX_RTTI`, `__PIC__`, `_REENTRANT` under `-O2`,
/// `-fexceptions`, `-frtti`, `-fPIC`, `-pthread`; and `__AVX2__` under
/// `-mavx2`, re-check r5 N-4). Under the observer's
/// own `-fno-exceptions` or `-fno-rtti` (LLVM builds with both) the name
/// is unbound, and a test of an unbound name is not a predefine read, so
/// the group is neither counted nor indeterminate (an under-count, as for
/// `_MSC_VER`).
#[test]
fn wp216_r5_flag_driven_predefines() {
    let case = |name, dep, args| Wp216R5Case { name, extra: &[], main_head: "", dep, args };
    let cases = [
        (
            case(
                "wp216-r5-optimize",
                "#ifndef __OPTIMIZE__\n#include \"../own/own.h\"\n#endif\n",
                &[b"-O2"],
            ),
            (None, 0, 1),
        ),
        (
            case(
                "wp216-r5-optimize-o0",
                "#ifdef __OPTIMIZE__\n#include \"../own/own.h\"\n#endif\n",
                &[b"-O0"],
            ),
            (None, 0, 0),
        ),
        (
            case(
                "wp216-r5-except",
                "#if !__cpp_exceptions\n#include \"../own/own.h\"\n#endif\n",
                &[],
            ),
            (None, 0, 1),
        ),
        (
            case(
                "wp216-r5-noexcept",
                "#if __cpp_exceptions\n#include \"../own/own.h\"\n#endif\n",
                &[b"-fno-exceptions"],
            ),
            (None, 0, 0),
        ),
        (
            case("wp216-r5-rtti", "#ifndef __GXX_RTTI\n#include \"../own/own.h\"\n#endif\n", &[]),
            (None, 0, 1),
        ),
        (
            case(
                "wp216-r5-nortti",
                "#ifdef __GXX_RTTI\n#include \"../own/own.h\"\n#endif\n",
                &[b"-fno-rtti"],
            ),
            (None, 0, 0),
        ),
        (
            case(
                "wp216-r5-pic",
                "#ifndef __PIC__\n#include \"../own/own.h\"\n#endif\n",
                &[b"-fPIC"],
            ),
            (None, 0, 1),
        ),
        (
            case(
                "wp216-r5-pthread",
                "#ifndef _REENTRANT\n#include \"../own/own.h\"\n#endif\n",
                &[b"-pthread"],
            ),
            (None, 0, 1),
        ),
        // `-m*` (re-check r5 N-4, probes `r5-m-avx2`, `r5-m-noavx2`): clang
        // 19 `-dM -E` binds `__AVX2__` under `-mavx2`, and `-H` enters
        // `own/own.h` through `#ifndef __AVX2__` only without it
        // (`.build/review-216-r5/clang/m`).
        (
            case(
                "wp216-r5-m-avx2",
                "#ifndef __AVX2__\n#include \"../own/own.h\"\n#endif\n",
                &[b"--target=x86_64-unknown-linux-gnu", b"-mavx2"],
            ),
            (None, 0, 1),
        ),
        // Without `-mavx2` the name is unbound: neither counted nor
        // indeterminate.
        (
            case(
                "wp216-r5-m-noavx2",
                "#ifdef __AVX2__\n#include \"../own/own.h\"\n#endif\n",
                &[b"--target=x86_64-unknown-linux-gnu"],
            ),
            (None, 0, 0),
        ),
    ];
    for (c, want) in &cases {
        let (_scratch, answer) = wp216_r5_answer(c);
        assert_eq!(answer, *want, "{}", c.name);
    }
}

/// KNOWN LIMIT, pinned (WP-216 round 5, re-check N-3, probe
/// `rv-undef-under-predef`; split out by the closing commit, re-check r5
/// N-5; `spec/verify.md` §2.1 (iii); ledger row 86): an `#undef` of a
/// predefine in a group a predefine governs behaves as a definition there
/// (F-1): the predefine bit is a direct read, so a later group that tests
/// the undefined name is neither counted nor indeterminate. That is an
/// under-count of the predefine counter: another standard skips the
/// `#undef` and enters the group. When Kiln carries the predefine bit
/// through definitions and `#undef`s (the transitive bit of Kiln WP-3963,
/// after WP-3852), the answer becomes counted, `(None, 0, 1)`, and this
/// test fails: move the case to `wp216_r5_undef_of_a_predefine`.
#[test]
fn known_limit_wp216_r5_undef_of_a_predefine_not_counted() {
    let case = Wp216R5Case {
        name: "wp216-r5-undef-under-predef",
        extra: &[],
        main_head: "",
        dep: "#if __cplusplus >= 201103L\n#undef __STDC_HOSTED__\n#endif\n\
              #ifdef __STDC_HOSTED__\n#include \"../own/own.h\"\n#endif\n",
        args: &[],
    };
    let (_scratch, answer) = wp216_r5_answer(&case);
    assert_eq!(answer, (None, 0, 0), "{}", case.name);
}

/// WP-216 round 5, re-check N-3 (probe `rv-undef-under-d`; `spec/verify.md`
/// §2.1 (iii)): an `#undef` of a predefine in a group a `-D` governs is a
/// derived command-line event, so the later group that tests the name is
/// indeterminate. The predefine case is
/// `known_limit_wp216_r5_undef_of_a_predefine_not_counted`.
#[test]
fn wp216_r5_undef_of_a_predefine() {
    let iii = Some(Cause::Unsupported("kiln/skipped-include-rows"));
    let case = Wp216R5Case {
        name: "wp216-r5-undef-under-d",
        extra: &[],
        main_head: "",
        dep: "#ifdef CMD_X\n#undef __STDC_HOSTED__\n#endif\n\
              #if defined(__STDC_HOSTED__) && __cplusplus >= 201103L\n\
              #include \"../own/own.h\"\n#endif\n",
        args: &[b"-DCMD_X"],
    };
    let (_scratch, answer) = wp216_r5_answer(&case);
    assert_eq!(answer, (iii, 1, 0), "{}", case.name);
}

/// KNOWN LIMIT, pinned (WP-216 closing commit, re-check r5 SF-A, probes
/// `r5-i1-*`, `r5-i2-undef-ro`, `r5-u1`; `spec/verify.md` §2.1 (iii), §7.2;
/// ledger row 86): a forced include (`-include`, as `CMake`'s precompiled
/// header `cmake_pch.hxx` is given) is command-line input, but Kiln records
/// its `#define`s and `#undef`s as made in the file, not on the command
/// line. So a forced file that defines a predefine's name identically
/// (`#define _GNU_SOURCE 1`) hides the predefine: the group is neither
/// counted nor indeterminate, wherever the file lives (read-only, outside
/// both roots), and an owned one gives the owned-macro cause (fails
/// closed). A forced `#undef _GNU_SOURCE` is worse: the observer's own
/// command line alone decides the group, and verify says nothing, while
/// the same effect spelled `-U_GNU_SOURCE` is indeterminate.
///
/// clang 19 proof (`.build/review-216-r5/clang/i1`, `i2u`; `clang++
/// -std=c++17 -fsyntax-only -H`): in `i1`, `-E -P` output is byte for byte
/// the same with and without `-include dep/pre.h`, `-Wall` gives no
/// redefinition warning and `-dM` is the same; under
/// `--target=x86_64-apple-darwin` (no `_GNU_SOURCE` predefine) `dep/dep.h`
/// enters `own/own.h` without the `-include` and not with it, so the
/// forced file decides the group. In `i2u` (`#ifdef _GNU_SOURCE`),
/// `own/own.h` is entered without the `-include` and not with it, nor with
/// `-U_GNU_SOURCE`.
///
/// Slip does not detect forced includes itself (that would be fix-up
/// infrastructure): Kiln WP-3971 (`761ca8639`, at the pin since WP-237)
/// tags `#define`/`#undef` in `-include` and `-imacros` files as
/// `DefSource::ForcedInclude` (`is_command_line() == true`). Slip's
/// `crates/slip_kiln/src/inclusions.rs` (`is_command_line` checks at lines
/// 764, 765, 889) still compares `== DefSource::CommandLine`, so forced
/// includes — including forced `#undef _GNU_SOURCE` — continue to fail open
/// until follow-up **WP-242** wires `DefSource::is_command_line()` /
/// `Provenance`. Once WP-242 wires them, every forced case here moves to
/// `(iii, 1, 0)`, as its `-U_GNU_SOURCE` twin is today, and this test
/// fails: move them to a non-`known_limit_` test.
#[test]
fn known_limit_wp216_r5_forced_include_hides_a_predefine() {
    const PRE: &[(&str, &str)] = &[
        ("dep/pre.h", "#define _GNU_SOURCE 1\n"),
        ("own/pre.h", "#define _GNU_SOURCE 1\n"),
        ("../wp216-r5-pre-out.h", "#define _GNU_SOURCE 1\n"),
    ];
    const UNDEF: &[(&str, &str)] = &[("dep/pre.h", "#undef _GNU_SOURCE\n")];
    const NDEF: &str = "#ifndef _GNU_SOURCE\n#include \"../own/own.h\"\n#endif\n";
    const IFDEF: &str = "#ifdef _GNU_SOURCE\n#include \"../own/own.h\"\n#endif\n";
    let iii = Some(Cause::Unsupported("kiln/skipped-include-rows"));
    let owned = Some(Cause::Unsupported("ownership/skipped-group-reads-owned-macro"));
    let case = |name, extra, dep, args| Wp216R5Case { name, extra, main_head: "", dep, args };
    let cases = [
        // No forced include: the predefine decides, counted.
        (case("wp216-r5-i1-base", PRE, NDEF, &[]), (None, 0, 1)),
        // A read-only forced file repeats the predefine: invisible.
        (case("wp216-r5-i1-ro", PRE, NDEF, &[b"-include", b"{root}/dep/pre.h"]), (None, 0, 0)),
        // The same file outside both roots.
        (
            case("wp216-r5-i1-out", PRE, NDEF, &[b"-include", b"{root}/../wp216-r5-pre-out.h"]),
            (None, 0, 0),
        ),
        // An owned forced file: the owned-macro cause.
        (case("wp216-r5-i1-own", PRE, NDEF, &[b"-include", b"{root}/own/pre.h"]), (owned, 0, 0)),
        // A read-only forced `#undef` of the predefine: invisible.
        (
            case("wp216-r5-i2-undef-ro", UNDEF, IFDEF, &[b"-include", b"{root}/dep/pre.h"]),
            (None, 0, 0),
        ),
        // Its twin spelled `-U_GNU_SOURCE`: indeterminate.
        (case("wp216-r5-i2-undef-u", &[], IFDEF, &[b"-U_GNU_SOURCE"]), (iii, 1, 0)),
    ];
    for (c, want) in &cases {
        let (_scratch, answer) = wp216_r5_answer(c);
        assert_eq!(answer, *want, "{}", c.name);
    }
}

/// WA-1's shapes (review of rounds 1-2, probes `zz216-derived-taken` and
/// `zz216-derived-value`): a `-D` reaches a read-only inclusion's
/// condition through a `#define` made in a group the `-D` governs.
/// `clang++ -E -H` enters `own/own.h` from `dep/dep.h` without `-DCMD_A`
/// and not with it, so another build of the dependency includes owned
/// code.
const WA1_DERIVED: &[(&str, &str)] = &[
    (
        "wp216-r3-derived-taken",
        "#ifdef CMD_A\n#define DEP_NO_OWN 1\n#endif\n#ifndef DEP_NO_OWN\n#include \"../own/own.h\"\n#endif\n",
    ),
    (
        "wp216-r3-derived-value",
        "#ifdef CMD_A\n#define USE_OWN 0\n#else\n#define USE_OWN 1\n#endif\n#if USE_OWN\n#include \"../own/own.h\"\n#endif\n",
    ),
];

/// One [`WA1_DERIVED`] case under `-DCMD_A`: the `<order>` cause, the
/// command-line groups counted, and whether `acme::T` is `made`.
fn wa1_derived(name: &str, dep: &str) -> (scratch::Scratch, (Option<Cause>, u64, bool)) {
    let own = "#pragma once\nnamespace acme { struct T { int v; }; }\n";
    let main =
        "#include \"own/own.h\"\n#include \"dep/dep.h\"\nint u(acme::T* p) { return p->v; }\n";
    let dep = format!("{dep}namespace dep_ns {{ void k(); }}\n");
    let root = wp180_disk_case(
        name,
        &[("own/own.h", own), ("dep/dep.h", dep.as_str()), ("main.cpp", main)],
    );
    let (out, ok) = wp180_disk_digest(&root, "main.cpp", &[b"-DCMD_A"], |_| {});
    let cause = out.causes.iter().find(|(k, _)| *k == ok).map(|(_, c)| *c);
    let counted: u64 = out.cmdline_skipped_groups.iter().map(|g| g.count).sum();
    let made = out.made.iter().any(|m| m.name == "acme::T");
    (root, (cause, counted, made))
}

/// WA-1's right answer: `<order>` indeterminate with limit (iii)'s cause.
/// Round 3 pinned the fails-open answer as a known limit pending Kiln
/// WP-3852. Round 4's merge of `main` brought WP-180 limit (iii)'s derived
/// command-line provenance (SF-F1: a `#define` made in a taken read-only
/// group that read a `-D` carries that `-D`), so the inclusion's group now
/// reads a derived command-line macro: it is counted, and it holds an
/// inclusion, so it is indeterminate. The pinned test was deleted.
#[test]
fn wp216_r3_wa1_derived_definition_is_indeterminate() {
    let iii = Some(Cause::Unsupported("kiln/skipped-include-rows"));
    // derived-taken: `#ifndef DEP_NO_OWN`; derived-value: the skipped
    // `#else` (it read `CMD_A`) and `#if USE_OWN`.
    let want = [(iii, 1, true), (iii, 2, true)];
    for (&(name, dep), want) in WA1_DERIVED.iter().zip(want) {
        let (_scratch, answer) = wa1_derived(name, dep);
        assert_eq!(answer, want, "{name}");
    }
}

/// WP-216 round 3, MF-1 (mutant M10): limit (iii) in an imported image.
/// Kiln's record carries no conditional of an imported image at this pin
/// (`slip_kiln` `known_limit_wp216_r3_an_imported_image_carries_no_conditional`),
/// so the image's skipped group is fabricated from a real one: the `-D`
/// group of read-only `dep/dep.h`, with its `#include`, is moved from its
/// row to `imported_skipped_conds` (the walk still sees its reads). With
/// Kiln's `has_skipped_inc` it makes `<order>` indeterminate with limit
/// (iii)'s cause, opened at the group; without one it is only counted.
#[test]
fn wp216_r3_limit_iii_in_an_imported_image() {
    use slip_kiln::inclusions::ImportedSkippedCond;
    let iii = Some(Cause::Unsupported("kiln/skipped-include-rows"));
    let own = "#pragma once\nnamespace acme { struct T { int v; }; }\n";
    let main =
        "#include \"own/own.h\"\n#include \"dep/dep.h\"\nint u(acme::T* p) { return p->v; }\n";
    let dep =
        "#ifndef CMD_IMG\n#include \"../own/own.h\"\n#endif\nnamespace dep_ns { void k(); }\n";
    let root = wp180_disk_case(
        "wp216-r3-image",
        &[("own/own.h", own), ("dep/dep.h", dep), ("main.cpp", main)],
    );
    let dep_real = std::fs::canonicalize(root.join("dep/dep.h")).unwrap();
    let dep_real = dep_real.as_os_str().as_encoded_bytes().to_vec();
    for has_skipped_inc in [true, false] {
        let (out, ok) = wp180_disk_digest_edited(&root, "main.cpp", &[b"-DCMD_IMG"], |inc, _| {
            let row = inc
                .rows
                .iter_mut()
                .find(|r| r.skipped_conds.iter().any(|c| c.has_skipped_inc))
                .expect("dep/dep.h's skipped group");
            let sc = row.skipped_conds.remove(0);
            inc.imported_skipped_conds.push(ImportedSkippedCond {
                hash: sc.hash,
                cond: sc.cond,
                file: row.file,
                import_at: row.hash,
                read_def_files: sc.read_def_files,
                has_skipped_inc,
            });
        });
        let cause = out.causes.iter().find(|(k, _)| *k == ok).map(|(_, c)| *c);
        let counted: u64 = out.cmdline_skipped_groups.iter().map(|g| g.count).sum();
        if has_skipped_inc {
            assert_eq!(cause, iii, "{:?}", out.causes);
            assert_eq!(out.skipped_group_opener, Some((dep_real.clone(), 1, 1)));
        } else {
            assert_eq!(cause, None, "{:?}", out.causes);
        }
        assert_eq!(counted, 1, "{has_skipped_inc}: {:?}", out.cmdline_skipped_groups);
    }
}

/// WP-180 limit (iii) follow-up (SF-F1, SF-F3 `f13`, N-F1 `f10`/`f11`, N-F2,
/// N-F3): command-line provenance propagation through derived `#define`,
/// `#undef`, `push_macro`/`pop_macro`, function-like macros, two headers,
/// `#elif`, controls, `f13` walk-route rule (2) refusal, short-circuited
/// operands (`f10`), faithful owned `push_macro`/`#undef`/`pop_macro` of `-D`
/// (`N-F2`), and conditional nesting (`N-F3`).
#[allow(
    clippy::too_many_lines,
    reason = "comprehensive adversarial matrix for items 1, 3, 4, 5, 6"
)]
#[test]
fn wp180_limit_iii_fu_sf_f1_derived_macros_and_items_3_4_5_6() {
    // Limit (iii) since WP-216 (operator decision D2): a command-line group,
    // derived ones included, that holds a skipped inclusion is indeterminate
    // (round 4 merged this test from main, where it was counted only).
    let iii = Some(Cause::Unsupported("kiln/skipped-include-rows"));
    let wa1 = Some(Cause::Unsupported("ownership/skipped-group-reads-owned-macro"));
    let cause = |o: &Output, ok| o.causes.iter().find(|(k, _)| *k == ok).map(|(_, c)| *c);
    let own = "#pragma once\nnamespace acme { struct T { int v; }; }\n";
    let main =
        "#include \"own/own.h\"\n#include \"dep/dep.h\"\nint u(acme::T* p) { return p->v; }\n";
    let dep_use_f = "#include \"cfg.h\"\n#if USE_F\n#include \"../own/own.h\"\n\
                     int dep_f(acme::T*);\n#endif\nnamespace dep_ns { void k(); }\n";
    let sites = |o: &Output| -> Vec<(String, u64, u64, Vec<String>)> {
        o.cmdline_skipped_groups
            .iter()
            .map(|g| {
                let name = String::from_utf8_lossy(&g.file);
                let tail = name.rsplit('/').next().unwrap_or(&name).to_owned();
                (tail, g.line, g.count, g.macros.clone())
            })
            .collect()
    };

    // 1. f01: derived `#define USE_F 0` under `#ifdef DEP_FAST`, fallback `#ifndef USE_F`.
    let cfg_f01 =
        "#ifdef DEP_FAST\n#define USE_F 0\n#endif\n#ifndef USE_F\n#define USE_F 1\n#endif\n";
    let root = wp180_disk_case(
        "wp180-fu-f01",
        &[("own/own.h", own), ("dep/cfg.h", cfg_f01), ("dep/dep.h", dep_use_f), ("main.cpp", main)],
    );
    let (out, ok) = wp180_disk_digest(&root, "main.cpp", &[b"-DDEP_FAST"], |_| {});
    assert_eq!(cause(&out, ok), iii);
    assert_eq!(
        sites(&out),
        vec![
            ("cfg.h".to_owned(), 4, 1, vec!["DEP_FAST".to_owned()]),
            ("dep.h".to_owned(), 2, 1, vec!["DEP_FAST".to_owned()]),
        ],
        "f01: {out:?}"
    );

    // 2. f01b: `#else` arm in `cfg.h` -> counts BOTH `cfg.h:3` and `dep.h:2`!
    let cfg_f01b = "#ifdef DEP_FAST\n#define USE_F 0\n#else\n#define USE_F 1\n#endif\n";
    let root = wp180_disk_case(
        "wp180-fu-f01b",
        &[
            ("own/own.h", own),
            ("dep/cfg.h", cfg_f01b),
            ("dep/dep.h", dep_use_f),
            ("main.cpp", main),
        ],
    );
    let (out, ok) = wp180_disk_digest(&root, "main.cpp", &[b"-DDEP_FAST"], |_| {});
    assert_eq!(cause(&out, ok), iii);
    assert_eq!(
        sites(&out),
        vec![
            ("cfg.h".to_owned(), 3, 1, vec!["DEP_FAST".to_owned()]),
            ("dep.h".to_owned(), 2, 1, vec!["DEP_FAST".to_owned()]),
        ],
        "f01b: {out:?}"
    );

    // 3. Derived through two headers (`cfg1.h` includes `cfg2.h` inside `#ifdef DEP_FAST`).
    let cfg2 = "#define USE_F 0\n";
    let cfg1 = "#ifdef DEP_FAST\n#include \"cfg2.h\"\n#endif\n\
                #ifndef USE_F\n#define USE_F 1\n#endif\n";
    let dep_two = "#include \"cfg1.h\"\n#if USE_F\n#include \"../own/own.h\"\n\
                   int dep_f(acme::T*);\n#endif\nnamespace dep_ns { void k(); }\n";
    let root = wp180_disk_case(
        "wp180-fu-two-hdr",
        &[
            ("own/own.h", own),
            ("dep/cfg2.h", cfg2),
            ("dep/cfg1.h", cfg1),
            ("dep/dep.h", dep_two),
            ("main.cpp", main),
        ],
    );
    let (out, ok) = wp180_disk_digest(&root, "main.cpp", &[b"-DDEP_FAST"], |_| {});
    assert_eq!(cause(&out, ok), iii);
    assert_eq!(
        sites(&out),
        vec![
            ("cfg1.h".to_owned(), 4, 1, vec!["DEP_FAST".to_owned()]),
            ("dep.h".to_owned(), 2, 1, vec!["DEP_FAST".to_owned()]),
        ]
    );

    // 4. Two-hop derivation across two headers (`DEP_FAST` -> `MID` -> `USE_F`).
    let cfg_hop1 = "#ifdef DEP_FAST\n#define MID 1\n#endif\n";
    let cfg_hop2 =
        "#include \"hop1.h\"\n#ifdef MID\n#define USE_F 0\n#else\n#define USE_F 1\n#endif\n";
    let dep_hop = "#include \"hop2.h\"\n#if USE_F\n#include \"../own/own.h\"\n\
                   int dep_f(acme::T*);\n#endif\nnamespace dep_ns { void k(); }\n";
    let root = wp180_disk_case(
        "wp180-fu-two-hop",
        &[
            ("own/own.h", own),
            ("dep/hop1.h", cfg_hop1),
            ("dep/hop2.h", cfg_hop2),
            ("dep/dep.h", dep_hop),
            ("main.cpp", main),
        ],
    );
    let (out, ok) = wp180_disk_digest(&root, "main.cpp", &[b"-DDEP_FAST"], |_| {});
    assert_eq!(cause(&out, ok), iii);
    assert_eq!(
        sites(&out),
        vec![
            ("dep.h".to_owned(), 2, 1, vec!["DEP_FAST".to_owned()]),
            ("hop2.h".to_owned(), 4, 1, vec!["DEP_FAST".to_owned()]),
        ]
    );

    // 5. Derived through a function-like macro (`USE_F(x)`).
    let cfg_fn = "#ifdef DEP_FAST\n#define USE_F(x) 0\n#else\n#define USE_F(x) (x)\n#endif\n";
    let dep_fn = "#include \"cfg.h\"\n#if USE_F(1)\n#include \"../own/own.h\"\n\
                  int dep_f(acme::T*);\n#endif\nnamespace dep_ns { void k(); }\n";
    let root = wp180_disk_case(
        "wp180-fu-fn-macro",
        &[("own/own.h", own), ("dep/cfg.h", cfg_fn), ("dep/dep.h", dep_fn), ("main.cpp", main)],
    );
    let (out, ok) = wp180_disk_digest(&root, "main.cpp", &[b"-DDEP_FAST"], |_| {});
    assert_eq!(cause(&out, ok), iii);
    assert_eq!(
        sites(&out),
        vec![
            ("cfg.h".to_owned(), 3, 1, vec!["DEP_FAST".to_owned()]),
            ("dep.h".to_owned(), 2, 1, vec!["DEP_FAST".to_owned()]),
        ]
    );

    // 6. Derived through `#undef` under `-D`.
    let cfg_undef = "#define USE_F 1\n#ifdef DEP_FAST\n#undef USE_F\n#endif\n";
    let dep_undef = "#include \"cfg.h\"\n#ifdef USE_F\n#include \"../own/own.h\"\n\
                     int dep_f(acme::T*);\n#endif\nnamespace dep_ns { void k(); }\n";
    let root = wp180_disk_case(
        "wp180-fu-undef",
        &[
            ("own/own.h", own),
            ("dep/cfg.h", cfg_undef),
            ("dep/dep.h", dep_undef),
            ("main.cpp", main),
        ],
    );
    let (out, ok) = wp180_disk_digest(&root, "main.cpp", &[b"-DDEP_FAST"], |_| {});
    assert_eq!(cause(&out, ok), iii);
    assert_eq!(sites(&out), vec![("dep.h".to_owned(), 2, 1, vec!["DEP_FAST".to_owned()])]);

    // 7a. Derived through `push_macro`/`pop_macro`: pop inside `#ifdef DEP_FAST`.
    let cfg_pop_in_d = "#define USE_F 0\n#pragma push_macro(\"USE_F\")\n#define USE_F 1\n\
                        #ifdef DEP_FAST\n#pragma pop_macro(\"USE_F\")\n#endif\n";
    let root = wp180_disk_case(
        "wp180-fu-pop-in-d",
        &[
            ("own/own.h", own),
            ("dep/cfg.h", cfg_pop_in_d),
            ("dep/dep.h", dep_use_f),
            ("main.cpp", main),
        ],
    );
    let (out, ok) = wp180_disk_digest(&root, "main.cpp", &[b"-DDEP_FAST"], |_| {});
    // Design 180r3 G1 (§2.4, a judged read of an evented name): `USE_F` has a stack event,
    // so rule (2) (d) refuses the judged group, which is then never counted. P3: not refused, counted `[DEP_FAST]`.
    // clang: -DDEP_FAST 0, none 1.
    assert_eq!(cause(&out, ok), wa1, "7a");
    assert!(sites(&out).is_empty(), "7a: {out:?}");

    // 7b. Derived through `push_macro`/`pop_macro`: push inside `#ifdef DEP_FAST`.
    let cfg_push_in_d = "#define USE_F 0\n#ifdef DEP_FAST\n#pragma push_macro(\"USE_F\")\n#endif\n\
                         #define USE_F 1\n#pragma pop_macro(\"USE_F\")\n";
    let root = wp180_disk_case(
        "wp180-fu-push-in-d",
        &[
            ("own/own.h", own),
            ("dep/cfg.h", cfg_push_in_d),
            ("dep/dep.h", dep_use_f),
            ("main.cpp", main),
        ],
    );
    let (out, ok) = wp180_disk_digest(&root, "main.cpp", &[b"-DDEP_FAST"], |_| {});
    // Design 180r3 G1 (§2.4, a judged read of an evented name): `USE_F` has a stack event,
    // so rule (2) (d) refuses the judged group, which is then never counted. P3: not refused, counted `[DEP_FAST]`.
    // clang: -DDEP_FAST 0, none 1.
    assert_eq!(cause(&out, ok), wa1, "7b");
    assert!(sites(&out).is_empty(), "7b: {out:?}");

    // 7c. Derived through `push_macro`/`pop_macro`: unconditional push stolen by pop inside `-D`.
    let cfg_stolen_by_d = "#define USE_F 1\n#pragma push_macro(\"USE_F\")\n#define USE_F 0\n\
                           #ifdef DEP_FAST\n#pragma pop_macro(\"USE_F\")\n#endif\n\
                           #define USE_F 0\n#pragma pop_macro(\"USE_F\")\n";
    let root = wp180_disk_case(
        "wp180-fu-stolen-by-d",
        &[
            ("own/own.h", own),
            ("dep/cfg.h", cfg_stolen_by_d),
            ("dep/dep.h", dep_use_f),
            ("main.cpp", main),
        ],
    );
    let (out, ok) = wp180_disk_digest(&root, "main.cpp", &[b"-DDEP_FAST"], |_| {});
    // Design 180r3 G1 (§2.4, a judged read of an evented name): `USE_F` has a stack event,
    // so rule (2) (d) refuses the judged group, which is then never counted. P3: not refused, counted `[DEP_FAST]`.
    // clang: -DDEP_FAST 0, none 1.
    assert_eq!(cause(&out, ok), wa1, "7c");
    assert!(sites(&out).is_empty(), "7c: {out:?}");

    // 7d. Derived through `push_macro`/`pop_macro`: pop inside `-D` restores undefined.
    let cfg_pop_undef = "#pragma push_macro(\"USE_F\")\n#define USE_F 1\n\
                         #ifdef DEP_FAST\n#pragma pop_macro(\"USE_F\")\n#endif\n";
    let root = wp180_disk_case(
        "wp180-fu-pop-undef-in-d",
        &[
            ("own/own.h", own),
            ("dep/cfg.h", cfg_pop_undef),
            ("dep/dep.h", dep_undef),
            ("main.cpp", main),
        ],
    );
    let (out, ok) = wp180_disk_digest(&root, "main.cpp", &[b"-DDEP_FAST"], |_| {});
    // Design 180r3 G1 (§2.4, a judged read of an evented name): `USE_F` has a stack event,
    // so rule (2) (d) refuses the judged group, which is then never counted. P3: not refused, counted `[DEP_FAST]`.
    // clang: -DDEP_FAST 0, none 1.
    assert_eq!(cause(&out, ok), wa1, "7d");
    assert!(sites(&out).is_empty(), "7d: {out:?}");

    // 7e. Derived `#define USE_F 0` saved by push, overridden, then faithfully restored by pop.
    let cfg_restore_derived = "#ifdef DEP_FAST\n#define USE_F 0\n#else\n#define USE_F 1\n#endif\n\
                               #pragma push_macro(\"USE_F\")\n#define USE_F 1\n\
                               #pragma pop_macro(\"USE_F\")\n";
    let root = wp180_disk_case(
        "wp180-fu-restore-derived",
        &[
            ("own/own.h", own),
            ("dep/cfg.h", cfg_restore_derived),
            ("dep/dep.h", dep_use_f),
            ("main.cpp", main),
        ],
    );
    let (out, ok) = wp180_disk_digest(&root, "main.cpp", &[b"-DDEP_FAST"], |_| {});
    // Design 180r3 G1 (§2.4, a judged read of an evented name): `USE_F` has a stack event,
    // so rule (2) (d) refuses the judged group, which is then never counted. P3: not refused, dep.h's group counted `[DEP_FAST]` too.
    // clang: -DDEP_FAST 0, none 1. cfg.h's `#else` (no evented read) is still counted.
    assert_eq!(cause(&out, ok), wa1, "7e");
    assert_eq!(sites(&out), vec![("cfg.h".to_owned(), 3, 1, vec!["DEP_FAST".to_owned()])]);

    // 8a. Derived value used by `#elif` (`#if 0` not counted; `#elif USE_F` counted).
    let dep_elif = "#include \"cfg.h\"\n#if 0\nint dead();\n#elif USE_F\n\
                    #include \"../own/own.h\"\nint dep_f(acme::T*);\n#endif\n\
                    namespace dep_ns { void k(); }\n";
    let root = wp180_disk_case(
        "wp180-fu-elif",
        &[("own/own.h", own), ("dep/cfg.h", cfg_f01b), ("dep/dep.h", dep_elif), ("main.cpp", main)],
    );
    let (out, ok) = wp180_disk_digest(&root, "main.cpp", &[b"-DDEP_FAST"], |_| {});
    assert_eq!(cause(&out, ok), iii);
    assert_eq!(
        sites(&out),
        vec![
            ("cfg.h".to_owned(), 3, 1, vec!["DEP_FAST".to_owned()]),
            ("dep.h".to_owned(), 4, 1, vec!["DEP_FAST".to_owned()]),
        ]
    );

    // 8b. Derived `#define USE_F 0` made inside `#elif defined(DEP_FAST)` taken branch.
    let cfg_elif_def = "#if 0\n#define USE_F 2\n#elif defined(DEP_FAST)\n#define USE_F 0\n\
                        #else\n#define USE_F 1\n#endif\n";
    let root = wp180_disk_case(
        "wp180-fu-elif-def",
        &[
            ("own/own.h", own),
            ("dep/cfg.h", cfg_elif_def),
            ("dep/dep.h", dep_use_f),
            ("main.cpp", main),
        ],
    );
    let (out, ok) = wp180_disk_digest(&root, "main.cpp", &[b"-DDEP_FAST"], |_| {});
    assert_eq!(cause(&out, ok), iii);
    assert_eq!(
        sites(&out),
        vec![
            ("cfg.h".to_owned(), 5, 1, vec!["DEP_FAST".to_owned()]),
            ("dep.h".to_owned(), 2, 1, vec!["DEP_FAST".to_owned()]),
        ]
    );

    // 9a. Control: unconditional read-only `#define` override clears derived provenance.
    let cfg_override = "#ifdef DEP_FAST\n#define USE_F 0\n#endif\n#define USE_F 0\n";
    let root = wp180_disk_case(
        "wp180-fu-override-ctrl",
        &[
            ("own/own.h", own),
            ("dep/cfg.h", cfg_override),
            ("dep/dep.h", dep_use_f),
            ("main.cpp", main),
        ],
    );
    let (out, ok) = wp180_disk_digest(&root, "main.cpp", &[b"-DDEP_FAST"], |_| {});
    assert_eq!(cause(&out, ok), None);
    assert!(out.cmdline_skipped_groups.is_empty(), "override ctrl: {out:?}");

    // 9b. Control: unconditional read-only `#undef` override clears derived provenance.
    let cfg_undef_over = "#ifdef DEP_FAST\n#define USE_F 0\n#endif\n#undef USE_F\n";
    let root = wp180_disk_case(
        "wp180-fu-undef-over-ctrl",
        &[
            ("own/own.h", own),
            ("dep/cfg.h", cfg_undef_over),
            ("dep/dep.h", dep_undef),
            ("main.cpp", main),
        ],
    );
    let (out, ok) = wp180_disk_digest(&root, "main.cpp", &[b"-DDEP_FAST"], |_| {});
    assert_eq!(cause(&out, ok), None);
    assert!(out.cmdline_skipped_groups.is_empty(), "undef override ctrl: {out:?}");

    // 9c. Control: owned `#ifdef DEP_FAST / #include "dep/ro.h" / #endif` does NOT poison
    //     unconditional `#define R 0` inside `dep/ro.h` (ro_ctx required, like `infl`).
    let dep_ro = "#define R 0\n#if R\nint dead();\n#endif\nnamespace dep_ns { void k(); }\n";
    let main_own_if = "#include \"own/own.h\"\n#ifdef DEP_FAST\n#include \"dep/ro.h\"\n#endif\n\
                       int u(acme::T* p) { return p->v; }\n";
    let root = wp180_disk_case(
        "wp180-fu-own-if-ro-inc",
        &[("own/own.h", own), ("dep/ro.h", dep_ro), ("main.cpp", main_own_if)],
    );
    let (out, ok) = wp180_disk_digest(&root, "main.cpp", &[b"-DDEP_FAST"], |_| {});
    assert_eq!(cause(&out, ok), None);
    assert!(out.cmdline_skipped_groups.is_empty(), "owned if around ro include: {out:?}");

    // 9d. Owned `#define USE_F 0` overriding derived `USE_F` still refuses rule (2), `groups=[]`.
    let main_own_over = "#include \"own/own.h\"\n#include \"dep/cfg.h\"\n#define USE_F 0\n\
                         #include \"dep/dep.h\"\nint u(acme::T* p) { return p->v; }\n";
    let dep_no_cfg = "#if USE_F\n#include \"../own/own.h\"\nint dep_f(acme::T*);\n#endif\n\
         namespace dep_ns { void k(); }\n";
    let root = wp180_disk_case(
        "wp180-fu-own-override",
        &[
            ("own/own.h", own),
            ("dep/cfg.h", "#ifdef DEP_FAST\n#define USE_F 0\n#endif\n"),
            ("dep/dep.h", dep_no_cfg),
            ("main.cpp", main_own_over),
        ],
    );
    let (out, ok) = wp180_disk_digest(&root, "main.cpp", &[b"-DDEP_FAST"], |_| {});
    assert_eq!(cause(&out, ok), wa1);
    assert!(out.cmdline_skipped_groups.is_empty(), "owned override must not count: {out:?}");

    // 10. Item 3 (SF-F3, `f13` — kills F-M1): rule (2) hit through the walk route
    //     (owned `#undef A` of read-only `A` combined with `-DX` in `#if defined(A) || !defined(X)`):
    //     must be refused `skipped-group-reads-owned-macro` with `cmdline_skipped_groups == []`.
    let dep_f13 = "#if defined(A) || !defined(X)\n#include \"../own/own.h\"\n\
                   int dep_f(acme::T*);\n#endif\nnamespace dep_ns { void k(); }\n";
    let main_f13 = "#include \"dep/pre.h\"\n#undef A\n#include \"dep/dep.h\"\n\
                    #include \"own/own.h\"\nint u(acme::T* p) { return p->v; }\n";
    let root = wp180_disk_case(
        "wp180-fu-f13",
        &[
            ("own/own.h", own),
            ("dep/pre.h", "#define A 1\n"),
            ("dep/dep.h", dep_f13),
            ("main.cpp", main_f13),
        ],
    );
    let (out, ok) = wp180_disk_digest(&root, "main.cpp", &[b"-DX"], |_| {});
    assert_eq!(cause(&out, ok), wa1, "f13 must be refused by rule (2)");
    assert!(
        out.cmdline_skipped_groups.is_empty(),
        "f13 (F-M1): walk-route rule (2) refusal must not record cmdline groups: {:?}",
        out.cmdline_skipped_groups
    );

    // 11. Item 4 (N-F1, `f10`): short-circuited operand `#if 0 && CMD_X` with `-DCMD_X=1`
    //     is counted as an upper bound.
    let dep_f10 = "#if 0 && CMD_X\nint dead();\n#endif\nnamespace dep_ns { void k(); }\n";
    let root = wp180_disk_case(
        "wp180-fu-f10",
        &[("own/own.h", own), ("dep/dep.h", dep_f10), ("main.cpp", main)],
    );
    let (out, ok) = wp180_disk_digest(&root, "main.cpp", &[b"-DCMD_X=1"], |_| {});
    assert_eq!(cause(&out, ok), None);
    assert_eq!(sites(&out), vec![("dep.h".to_owned(), 1, 1, vec!["CMD_X".to_owned()])]);

    // 12. Item 5 (N-F2): faithful owned `push_macro`/`#undef`/`pop_macro` of `-DCMD_D=1`.
    //     Was counted, not refused; design 180r3 G1 refuses it (§2.4: an owned bracket alone,
    //     `o2`'s class). clang: -DCMD_D=1 0, none 1. P3: not refused, counted `[CMD_D]`.
    let dep_nf2 = "#ifndef CMD_D\n#include \"../own/own.h\"\nint dep_f(acme::T*);\n#endif\n\
                   namespace dep_ns { void k(); }\n";
    let main_nf2 = "#pragma push_macro(\"CMD_D\")\n#undef CMD_D\n#pragma pop_macro(\"CMD_D\")\n\
                    #include \"own/own.h\"\n#include \"dep/dep.h\"\n\
                    int u(acme::T* p) { return p->v; }\n";
    let root = wp180_disk_case(
        "wp180-fu-nf2",
        &[("own/own.h", own), ("dep/dep.h", dep_nf2), ("main.cpp", main_nf2)],
    );
    let (out, ok) = wp180_disk_digest(&root, "main.cpp", &[b"-DCMD_D=1"], |_| {});
    assert_eq!(cause(&out, ok), wa1, "N-F2: CMD_D is evented");
    assert!(sites(&out).is_empty(), "N-F2: {out:?}");

    // 13. Item 6 (N-F3, nesting rule):
    //     (a) `Dead` conditional nested inside skipped `-D` group -> counted ONCE (outer only).
    //     (b) Skipped `#if 0` nested inside taken `-D` group -> NOT counted.
    //     (c) Skipped `#if USE_F` nested inside taken `-D` group where `USE_F` was derived there -> counted.
    let dep_nest = "#ifndef DEP_FAST\n#ifdef INNER\nint dead_nested();\n#endif\n#endif\n\
                    #ifdef DEP_FAST\n#if 0\nint dead_zero();\n#endif\n\
                    #define USE_F 0\n#if USE_F\nint dead_derived();\n#endif\n#endif\n\
                    namespace dep_ns { void k(); }\n";
    let root = wp180_disk_case(
        "wp180-fu-nf3-nesting",
        &[("own/own.h", own), ("dep/dep.h", dep_nest), ("main.cpp", main)],
    );
    let (out, ok) = wp180_disk_digest(&root, "main.cpp", &[b"-DDEP_FAST"], |_| {});
    assert_eq!(cause(&out, ok), None);
    assert_eq!(
        sites(&out),
        vec![
            ("dep.h".to_owned(), 1, 1, vec!["DEP_FAST".to_owned()]),
            ("dep.h".to_owned(), 11, 1, vec!["DEP_FAST".to_owned()]),
        ],
        "N-F3 nesting: {out:?}"
    );
}

/// WP-180 limit (iii) Fix Round 1: WA-g1 (macro stack shift provenance for
/// `push_macro`/`pop_macro`: `g06a`, `g06c`, and all variant probes), WA-g2
/// (`#if !__has_include(CFG)` counted vs `#include CFG` named limit), and
/// SF-g1 (witnesses killing surviving mutants `G-M1`, `G-M3`, `G-M4`, `G-M5`).
#[allow(clippy::too_many_lines, reason = "comprehensive WA-g1, WA-g2, and SF-g1 variant matrix")]
#[test]
fn wp180_limit_iii_fr1_wa_g1_wa_g2_and_sf_g1() {
    // Limit (iii) since WP-216 (operator decision D2): a command-line group,
    // derived ones included, that holds a skipped inclusion is indeterminate
    // (round 4 merged this test from main, where it was counted only).
    let iii = Some(Cause::Unsupported("kiln/skipped-include-rows"));
    let cause = |o: &Output, ok| o.causes.iter().find(|(k, _)| *k == ok).map(|(_, c)| *c);
    let wa1 = Some(Cause::Unsupported("ownership/skipped-group-reads-owned-macro"));
    let own = "#pragma once\nnamespace acme { struct T { int v; }; }\n";
    let main =
        "#include \"own/own.h\"\n#include \"dep/dep.h\"\nint u(acme::T* p) { return p->v; }\n";
    let sites = |o: &Output| -> Vec<(String, u64, u64, Vec<String>)> {
        o.cmdline_skipped_groups
            .iter()
            .map(|g| {
                let name = String::from_utf8_lossy(&g.file);
                let tail = name.rsplit('/').next().unwrap_or(&name).to_owned();
                (tail, g.line, g.count, g.macros.clone())
            })
            .collect()
    };

    // WA-g1 (g06a): `push_macro("M")` inside `-DA` shifts the stack so a later
    // unconditional `pop_macro("M")` pops `0` instead of `1`, skipping `#if M`.
    let push_shift_g06a = "#define M 1\n#pragma push_macro(\"M\")\n#define M 0\n\
                    #pragma push_macro(\"M\")\n#ifdef A\n#pragma push_macro(\"M\")\n#endif\n\
                    #pragma pop_macro(\"M\")\n#pragma pop_macro(\"M\")\n\
                    #if M\n#include \"../own/own.h\"\nint dep_f(acme::T*);\n#endif\n\
                    namespace dep_ns { void k(); }\n";
    let root = wp180_disk_case(
        "wp180-fr1-g06a",
        &[("own/own.h", own), ("dep/dep.h", push_shift_g06a), ("main.cpp", main)],
    );
    let (out, ok) = wp180_disk_digest(&root, "main.cpp", &[b"-DA"], |_| {});
    // Design 180r3 G1 (§2.4, a judged read of an evented name): `M` has a stack event, so
    // rule (2) (d) refuses the judged group, which is then never counted. clang: -DA 0, none 1.
    // P3: not refused, counted `[A]`.
    assert_eq!(cause(&out, ok), wa1, "g06a");
    assert!(sites(&out).is_empty(), "g06a: {out:?}");

    // WA-g1 (g06a_ifdef): `push_macro("M")` inside `-DA` shifts the stack so a
    // later unconditional `pop_macro("M")` restores undefined, skipping `#ifdef M`.
    let push_shift_ifdef = "#define M 1\n#pragma push_macro(\"M\")\n#undef M\n\
                          #pragma push_macro(\"M\")\n#ifdef A\n#pragma push_macro(\"M\")\n#endif\n\
                          #pragma pop_macro(\"M\")\n#pragma pop_macro(\"M\")\n\
                          #ifdef M\n#include \"../own/own.h\"\nint dep_f(acme::T*);\n#endif\n\
                          namespace dep_ns { void k(); }\n";
    let root = wp180_disk_case(
        "wp180-fr1-g06a-ifdef",
        &[("own/own.h", own), ("dep/dep.h", push_shift_ifdef), ("main.cpp", main)],
    );
    let (out, ok) = wp180_disk_digest(&root, "main.cpp", &[b"-DA"], |_| {});
    // Design 180r3 G1 (§2.4, a judged read of an evented name): `M` has a stack event, so
    // rule (2) (d) refuses the judged group, which is then never counted. clang: -DA 0, none 1.
    // P3: not refused, counted `[A]`.
    assert_eq!(cause(&out, ok), wa1, "g06a_ifdef");
    assert!(sites(&out).is_empty(), "g06a_ifdef: {out:?}");

    // WA-g1 (g06c): `pop_macro("M")` inside `-DA` shifts the stack so a later
    // unconditional matched `pop_macro("M")` pops `0` instead of `1`, skipping `#if M`.
    let pop_shift_g06c = "#define M 0\n#pragma push_macro(\"M\")\n#define M 1\n\
                    #pragma push_macro(\"M\")\n#ifdef A\n#pragma pop_macro(\"M\")\n#endif\n\
                    #pragma pop_macro(\"M\")\n\
                    #if M\n#include \"../own/own.h\"\nint dep_f(acme::T*);\n#endif\n\
                    namespace dep_ns { void k(); }\n";
    let root = wp180_disk_case(
        "wp180-fr1-g06c",
        &[("own/own.h", own), ("dep/dep.h", pop_shift_g06c), ("main.cpp", main)],
    );
    let (out, ok) = wp180_disk_digest(&root, "main.cpp", &[b"-DA"], |_| {});
    // Design 180r3 G1 (§2.4, a judged read of an evented name): `M` has a stack event, so
    // rule (2) (d) refuses the judged group, which is then never counted. clang: -DA 0, none 1.
    // P3: not refused, counted `[A]`.
    assert_eq!(cause(&out, ok), wa1, "g06c");
    assert!(sites(&out).is_empty(), "g06c: {out:?}");

    // WA-g1 variant: nested conditional shift (`#ifdef A / #ifdef B / push_macro`).
    let dep_nested_push = "#define M 1\n#pragma push_macro(\"M\")\n#define M 0\n\
                           #pragma push_macro(\"M\")\n#ifdef A\n#ifdef B\n\
                           #pragma push_macro(\"M\")\n#endif\n#endif\n\
                           #pragma pop_macro(\"M\")\n#pragma pop_macro(\"M\")\n\
                           #if M\n#include \"../own/own.h\"\nint dep_f(acme::T*);\n#endif\n\
                           namespace dep_ns { void k(); }\n";
    let root = wp180_disk_case(
        "wp180-fr1-g06-nested-push",
        &[("own/own.h", own), ("dep/dep.h", dep_nested_push), ("main.cpp", main)],
    );
    let (out, ok) = wp180_disk_digest(&root, "main.cpp", &[b"-DA", b"-DB"], |_| {});
    // Design 180r3 G1 (§2.4, a judged read of an evented name): `M` has a stack event, so
    // rule (2) (d) refuses the judged group, which is then never counted. clang: -DA -DB 0, none 1.
    // P3: not refused, counted `[A, B]`.
    assert_eq!(cause(&out, ok), wa1, "nested push");
    assert!(sites(&out).is_empty(), "nested push: {out:?}");

    // WA-g1 variant: multiple sequential shifts on same name (`push` under `A`, `pop` under `B`).
    let dep_multi_shift = "#define M 0\n#pragma push_macro(\"M\")\n#define M 1\n\
                           #pragma push_macro(\"M\")\n#ifdef A\n#pragma push_macro(\"M\")\n#endif\n\
                           #ifdef B\n#pragma pop_macro(\"M\")\n#pragma pop_macro(\"M\")\n#endif\n\
                           #pragma pop_macro(\"M\")\n\
                           #if M\n#include \"../own/own.h\"\nint dep_f(acme::T*);\n#endif\n\
                           namespace dep_ns { void k(); }\n";
    let root = wp180_disk_case(
        "wp180-fr1-g06-multi-shift",
        &[("own/own.h", own), ("dep/dep.h", dep_multi_shift), ("main.cpp", main)],
    );
    let (out, ok) = wp180_disk_digest(&root, "main.cpp", &[b"-DA", b"-DB"], |_| {});
    // Design 180r3 G1 (§2.4, a judged read of an evented name): `M` has a stack event, so
    // rule (2) (d) refuses the judged group, which is then never counted. clang: -DA -DB 0, none 1.
    // P3: not refused, counted `[A, B]`.
    assert_eq!(cause(&out, ok), wa1, "multi shift");
    assert!(sites(&out).is_empty(), "multi shift: {out:?}");

    // WA-g1 variant: `push_macro` inside `#if A` and `pop_macro` inside `#else`
    // (tested under BOTH `-DA=1` and `-DA=0`).
    let if_push_taken = "#define M 1\n#pragma push_macro(\"M\")\n#define M 0\n\
                         #pragma push_macro(\"M\")\n#if A\n#pragma push_macro(\"M\")\n\
                         #else\n#pragma pop_macro(\"M\")\n#endif\n\
                         #pragma pop_macro(\"M\")\n#pragma pop_macro(\"M\")\n\
                         #if M\n#include \"../own/own.h\"\nint dep_f(acme::T*);\n#endif\n\
                         namespace dep_ns { void k(); }\n";
    let root = wp180_disk_case(
        "wp180-fr1-g06-if-else-1",
        &[("own/own.h", own), ("dep/dep.h", if_push_taken), ("main.cpp", main)],
    );
    let (out, ok) = wp180_disk_digest(&root, "main.cpp", &[b"-DA=1"], |_| {});
    // Design 180r3 G1 (§2.4, a judged read of an evented name): `M` has a stack event, so
    // rule (2) (d) refuses the judged group, which is then never counted. clang: -DA=1 0, -DA=0 1.
    // P3: not refused, counted line 12 counted `[A]` too.
    // The `#else` at line 7 reads no evented name and is still counted.
    assert_eq!(cause(&out, ok), wa1, "if-push/else-pop (-DA=1)");
    assert_eq!(
        sites(&out),
        vec![("dep.h".to_owned(), 7, 1, vec!["A".to_owned()])],
        "if-push/else-pop (-DA=1)"
    );

    let else_pop_taken = "#define M 0\n#pragma push_macro(\"M\")\n#define M 1\n\
                         #pragma push_macro(\"M\")\n#if A\n#pragma push_macro(\"M\")\n\
                         #else\n#pragma pop_macro(\"M\")\n#endif\n\
                         #pragma pop_macro(\"M\")\n\
                         #if M\n#include \"../own/own.h\"\nint dep_f(acme::T*);\n#endif\n\
                         namespace dep_ns { void k(); }\n";
    let root = wp180_disk_case(
        "wp180-fr1-g06-if-else-0",
        &[("own/own.h", own), ("dep/dep.h", else_pop_taken), ("main.cpp", main)],
    );
    let (out, ok) = wp180_disk_digest(&root, "main.cpp", &[b"-DA=0"], |_| {});
    // Design 180r3 G1 (§2.4, a judged read of an evented name): `M` has a stack event, so
    // rule (2) (d) refuses the judged group, which is then never counted. clang: -DA=0 0, -DA=1 1.
    // P3: not refused, counted line 11 counted `[A]` too.
    // The `#if A` group at line 5 reads no evented name and is still counted.
    assert_eq!(cause(&out, ok), wa1, "if-push/else-pop (-DA=0)");
    assert_eq!(
        sites(&out),
        vec![("dep.h".to_owned(), 5, 1, vec!["A".to_owned()])],
        "if-push/else-pop (-DA=0)"
    );

    // WA-g1 variant: shifts across `#include` boundaries (`shift.h` -> `inner_push.h` -> `dep.h`).
    let root = wp180_disk_case(
        "wp180-fr1-g06-across-inc",
        &[
            ("own/own.h", own),
            ("dep/inner_push.h", "#pragma push_macro(\"M\")\n"),
            (
                "dep/shift.h",
                "#define M 1\n#pragma push_macro(\"M\")\n#define M 0\n\
                 #pragma push_macro(\"M\")\n#ifdef A\n#include \"inner_push.h\"\n#endif\n",
            ),
            (
                "dep/dep.h",
                "#include \"shift.h\"\n#pragma pop_macro(\"M\")\n#pragma pop_macro(\"M\")\n\
                 #if M\n#include \"../own/own.h\"\nint dep_f(acme::T*);\n#endif\n\
                 namespace dep_ns { void k(); }\n",
            ),
            ("main.cpp", main),
        ],
    );
    let (out, ok) = wp180_disk_digest(&root, "main.cpp", &[b"-DA"], |_| {});
    // Design 180r3 G1 (§2.4, a judged read of an evented name): `M` has a stack event, so
    // rule (2) (d) refuses the judged group, which is then never counted. clang: -DA 0, none 1.
    // P3: not refused, counted `[A]`.
    assert_eq!(cause(&out, ok), wa1, "across include");
    assert!(sites(&out).is_empty(), "across include: {out:?}");

    // WA-g1 variant: two distinct macro names (isolation + independent tracking).
    let dep_two_iso = "#define M1 1\n#pragma push_macro(\"M1\")\n#define M1 0\n\
                       #pragma push_macro(\"M1\")\n#ifdef A\n#pragma push_macro(\"M1\")\n#endif\n\
                       #pragma pop_macro(\"M1\")\n#pragma pop_macro(\"M1\")\n\
                       #define M2 0\n#pragma push_macro(\"M2\")\n#define M2 1\n\
                       #pragma pop_macro(\"M2\")\n\
                       #if M1\nint dep_f(acme::T*);\n#endif\n\
                       #if M2\nint dead_m2();\n#endif\n\
                       namespace dep_ns { void k(); }\n";
    let root = wp180_disk_case(
        "wp180-fr1-g06-two-iso",
        &[("own/own.h", own), ("dep/dep.h", dep_two_iso), ("main.cpp", main)],
    );
    let (out, ok) = wp180_disk_digest(&root, "main.cpp", &[b"-DA"], |_| {});
    // Design 180r3 G1: `M1` and `M2` are evented. Their groups hold no inclusion, so they are
    // not judged and not refused; line 14 is no longer counted, its provenance came only
    // through the deleted stack model (limit (iii): an evented name never reaches the count).
    // clang: -DA 0, none 1 at line 14. P3: line 14 counted `[A]`.
    assert_eq!(cause(&out, ok), None);
    assert!(sites(&out).is_empty(), "two names isolation: {out:?}");

    let dep_two_both = "#define M1 1\n#pragma push_macro(\"M1\")\n#define M1 0\n\
                        #pragma push_macro(\"M1\")\n#ifdef A\n#pragma push_macro(\"M1\")\n#endif\n\
                        #pragma pop_macro(\"M1\")\n#pragma pop_macro(\"M1\")\n\
                        #define M2 0\n#pragma push_macro(\"M2\")\n#define M2 1\n\
                        #pragma push_macro(\"M2\")\n#ifdef B\n#pragma pop_macro(\"M2\")\n#endif\n\
                        #pragma pop_macro(\"M2\")\n\
                        #if M1\nint dep_f(acme::T*);\n#endif\n\
                        #if M2\nint dep_g(acme::T*);\n#endif\n\
                        namespace dep_ns { void k(); }\n";
    let root = wp180_disk_case(
        "wp180-fr1-g06-two-both",
        &[("own/own.h", own), ("dep/dep.h", dep_two_both), ("main.cpp", main)],
    );
    let (out, ok) = wp180_disk_digest(&root, "main.cpp", &[b"-DA", b"-DB"], |_| {});
    // Design 180r3 G1: as above, unjudged groups of evented names are neither refused nor
    // counted. clang: -DA -DB 0, none 1 at lines 18 and 21. P3: 18 `[A]`, 21 `[B]`.
    assert_eq!(cause(&out, ok), None);
    assert!(sites(&out).is_empty(), "two names independent provenance: {out:?}");

    // WA-g1 negative control: unconditional push/pop with no `-D` provenance stays 0.
    let dep_neg_ctrl = "#define M 0\n#pragma push_macro(\"M\")\n#define M 1\n\
                        #pragma push_macro(\"M\")\n#pragma pop_macro(\"M\")\n\
                        #pragma pop_macro(\"M\")\n#if M\nint dep_f(acme::T*);\n#endif\n\
                        namespace dep_ns { void k(); }\n";
    let root = wp180_disk_case(
        "wp180-fr1-g06-neg-ctrl",
        &[("own/own.h", own), ("dep/dep.h", dep_neg_ctrl), ("main.cpp", main)],
    );
    let (out, ok) = wp180_disk_digest(&root, "main.cpp", &[b"-DA"], |_| {});
    assert_eq!(cause(&out, ok), None);
    assert!(out.cmdline_skipped_groups.is_empty(), "neg ctrl: {out:?}");

    // WA-g2: `#if !__has_include(CFG)` with `-DCFG="cfg_fast.h"` IS counted,
    // while `#include CFG` is a named lower-bound limit (PpStream has no
    // reads for `#include` directives).
    let root = wp180_disk_case(
        "wp180-fr1-wa-g2-has-inc",
        &[
            ("own/own.h", own),
            ("dep/cfg_fast.h", "#define USE_F 0\n"),
            (
                "dep/dep.h",
                "#if !__has_include(CFG)\n#include \"../own/own.h\"\nint dep_f(acme::T*);\n\
                 #endif\nnamespace dep_ns { void k(); }\n",
            ),
            ("main.cpp", main),
        ],
    );
    let (out, ok) = wp180_disk_digest(&root, "main.cpp", &[b"-DCFG=\"cfg_fast.h\""], |_| {});
    assert_eq!(cause(&out, ok), iii);
    assert_eq!(
        sites(&out),
        vec![("dep.h".to_owned(), 1, 1, vec!["CFG".to_owned()])],
        "WA-g2 __has_include(CFG) must be counted"
    );

    let root = wp180_disk_case(
        "wp180-fr1-wa-g2-inc-limit",
        &[
            ("own/own.h", own),
            ("dep/cfg_fast.h", "#define USE_F 0\n"),
            (
                "dep/dep.h",
                "#include CFG\n#if USE_F\n#include \"../own/own.h\"\nint dep_f(acme::T*);\n\
                 #endif\nnamespace dep_ns { void k(); }\n",
            ),
            ("main.cpp", main),
        ],
    );
    let (out, ok) = wp180_disk_digest(&root, "main.cpp", &[b"-DCFG=\"cfg_fast.h\""], |_| {});
    // Design 180r3 G3 (§2.4, a computed include in read-only text): refused, rule (2) (g).
    // clang: -DCFG="cfg_fast.h" 0, a CFG naming a file that defines USE_F 1 (`g10`). P3:
    // per Kiln's shadow (KR-180r3); the count stays a named limit (L2).
    assert_eq!(cause(&out, ok), wa1, "WA-g2 #include CFG");
    assert!(out.cmdline_skipped_groups.is_empty(), "WA-g2 named limit (#include CFG): {out:?}");

    // SF-g1 (`G-M1`): `#undef X` inside `#ifdef B` ending a definition derived
    // from `A` must merge `def_cmdline[ended]` (`A`) as well as `here_cmd` (`B`).
    let undef_derived_gm1 = "#ifdef A\n#define X 1\n#endif\n#ifdef B\n#undef X\n#endif\n\
                   #ifdef X\n#include \"../own/own.h\"\nint dep_f(acme::T*);\n#endif\n\
                   namespace dep_ns { void k(); }\n";
    let root = wp180_disk_case(
        "wp180-fr1-gm1",
        &[("own/own.h", own), ("dep/dep.h", undef_derived_gm1), ("main.cpp", main)],
    );
    let (out, ok) = wp180_disk_digest(&root, "main.cpp", &[b"-DA", b"-DB"], |_| {});
    assert_eq!(cause(&out, ok), iii);
    assert_eq!(
        sites(&out),
        vec![("dep.h".to_owned(), 7, 1, vec!["A".to_owned(), "B".to_owned()])],
        "G-M1: #undef of derived X under B must attribute both A and B"
    );

    // SF-g1 (`G-M3`): owned `#else` and `#elif` around `#include "dep/ro.h"` must
    // NOT propagate `acc_cmdline` into `dep/ro.h` (`*ro` guard on `#elif`/`#else`).
    let dep_ro = "#define R 0\n#if R\nint dead();\n#endif\nnamespace dep_ns { void k(); }\n";
    let own_else_gm3 = "#include \"own/own.h\"\n#ifndef DEP_FAST\n#else\n\
                         #include \"dep/ro.h\"\n#endif\nint u(acme::T* p) { return p->v; }\n";
    let root = wp180_disk_case(
        "wp180-fr1-gm3-else",
        &[("own/own.h", own), ("dep/ro.h", dep_ro), ("main.cpp", own_else_gm3)],
    );
    let (out, ok) = wp180_disk_digest(&root, "main.cpp", &[b"-DDEP_FAST"], |_| {});
    assert_eq!(cause(&out, ok), None);
    assert!(out.cmdline_skipped_groups.is_empty(), "G-M3 owned #else: {out:?}");

    let own_elif_gm3 = "#include \"own/own.h\"\n#if 0\n#elif defined(DEP_FAST)\n\
                         #include \"dep/ro.h\"\n#endif\nint u(acme::T* p) { return p->v; }\n";
    let root = wp180_disk_case(
        "wp180-fr1-gm3-elif",
        &[("own/own.h", own), ("dep/ro.h", dep_ro), ("main.cpp", own_elif_gm3)],
    );
    let (out, ok) = wp180_disk_digest(&root, "main.cpp", &[b"-DDEP_FAST"], |_| {});
    assert_eq!(cause(&out, ok), None);
    assert!(out.cmdline_skipped_groups.is_empty(), "G-M3 owned #elif: {out:?}");

    // SF-g1 (`G-M4`): unconditional read-only `#define USE_F 0` after a
    // cmdline-tainted `pop_macro("USE_F")` MUST clear `cmdline_tainted`.
    let clear_taint_gm4 = "#define USE_F 0\n#pragma push_macro(\"USE_F\")\n#define USE_F 1\n\
                   #ifdef DEP_FAST\n#pragma pop_macro(\"USE_F\")\n#endif\n\
                   #define USE_F 0\n#if USE_F\nint dep_f(acme::T*);\n#endif\n\
                   namespace dep_ns { void k(); }\n";
    let root = wp180_disk_case(
        "wp180-fr1-gm4",
        &[("own/own.h", own), ("dep/dep.h", clear_taint_gm4), ("main.cpp", main)],
    );
    let (out, ok) = wp180_disk_digest(&root, "main.cpp", &[b"-DDEP_FAST"], |_| {});
    assert_eq!(cause(&out, ok), None);
    assert!(out.cmdline_skipped_groups.is_empty(), "G-M4 #define clears cmdline_tainted: {out:?}");

    // SF-g1 (`G-M5`): unmatched `pop_macro` after an earlier shift under `A`,
    // both when the macro is currently undefined (must set `cmdline_undef`)
    // and when the unmatched pop itself is under `B` (must merge both `A` & `B`).
    let unmatched_undef_gm5 = "#define USE_F 1\n#pragma push_macro(\"USE_F\")\n#define USE_F 0\n\
                         #ifdef A\n#pragma pop_macro(\"USE_F\")\n#endif\n\
                         #undef USE_F\n#ifdef B\n#pragma pop_macro(\"USE_F\")\n#endif\n\
                         #ifdef USE_F\n#include \"../own/own.h\"\nint dep_f(acme::T*);\n#endif\n\
                         namespace dep_ns { void k(); }\n";
    let root = wp180_disk_case(
        "wp180-fr1-gm5-undef",
        &[("own/own.h", own), ("dep/dep.h", unmatched_undef_gm5), ("main.cpp", main)],
    );
    let (out, ok) = wp180_disk_digest(&root, "main.cpp", &[b"-DA", b"-DB"], |_| {});
    // Design 180r3 G1 (§2.4, a judged read of an evented name): `USE_F` has a stack event, so
    // rule (2) (d) refuses the judged group, which is then never counted. clang: -DA -DB 0, none 1.
    // P3: not refused, counted `[A, B]`.
    assert_eq!(cause(&out, ok), wa1, "G-M5 undef");
    assert!(sites(&out).is_empty(), "G-M5 undef: {out:?}");

    let unmatched_def_gm5 = "#define USE_F 1\n#pragma push_macro(\"USE_F\")\n#define USE_F 0\n\
                       #ifdef A\n#pragma pop_macro(\"USE_F\")\n#endif\n\
                       #define USE_F 0\n#ifdef B\n#pragma pop_macro(\"USE_F\")\n#endif\n\
                       #if USE_F\n#include \"../own/own.h\"\nint dep_f(acme::T*);\n#endif\n\
                       namespace dep_ns { void k(); }\n";
    let root = wp180_disk_case(
        "wp180-fr1-gm5-def",
        &[("own/own.h", own), ("dep/dep.h", unmatched_def_gm5), ("main.cpp", main)],
    );
    let (out, ok) = wp180_disk_digest(&root, "main.cpp", &[b"-DA", b"-DB"], |_| {});
    // Design 180r3 G1 (§2.4, a judged read of an evented name): `USE_F` has a stack event, so
    // rule (2) (d) refuses the judged group, which is then never counted. clang: -DA -DB 0, none 1.
    // P3: not refused, counted `[A, B]`.
    assert_eq!(cause(&out, ok), wa1, "G-M5 def");
    assert!(sites(&out).is_empty(), "G-M5 def: {out:?}");
}

/// WP-180 fix round 3, SF-C3 (review C probe H2): an import of a
/// read-only header unit that includes an owned header entered first.
/// The header unit's inclusion of `own/own.h` does not chain back to the
/// import site, so the owned header is not tainted: `acme::T` is both
/// `made` and `fixed M`, which is wrong; the unit is kept safe only by
/// `<order>`'s `UnitInfo/imports` cause (every translation unit that
/// imports a header unit is indeterminate, `spec/verify.md` §2.1, §9.2).
/// The present list is pinned as known-wrong behind that cause.
#[test]
fn wp180_fr3_header_unit_known_wrong_behind_imports_h2() {
    use slip_digest::FixedAs;
    let cause = |o: &Output, ok| o.causes.iter().find(|(k, _)| *k == ok).map(|(_, c)| *c);
    let root = wp180_disk_case(
        "wp180-fr3-h2",
        &[
            ("own/own.h", "#pragma once\nnamespace acme { struct T { int v; }; }\n"),
            ("dep/wrap.h", "#include \"../own/own.h\"\nnamespace dep_ns { void k(); }\n"),
            ("dep/dep.h", "import \"wrap.h\";\n"),
            (
                "main.cpp",
                "#include \"own/own.h\"\n#include \"dep/dep.h\"\nint u(acme::T* p) { return p->v; }\n",
            ),
        ],
    );
    let (out, ok) = wp180_disk_digest(&root, "main.cpp", &[], |_| {});
    assert_eq!(cause(&out, ok), Some(Cause::Unaccounted("UnitInfo/imports")), "{:?}", out.causes);
    // Known wrong (the dependency's header unit was built against
    // `acme::T`): only the cause above keeps the unit from a verdict.
    assert!(out.made.iter().any(|m| m.name == "acme::T"), "H2 made: {:?}", out.made);
    assert!(
        out.fixed.iter().any(|f| f.as_ == FixedAs::M && f.name == "acme::T"),
        "H2 fixed: {:?}",
        out.fixed
    );
}

/// WP-180 fix round 3, SF-C2 (review C probe U2, mutant c6): a read-only
/// main file whose skipped group reads an owned guard (`OWN_H`, defined
/// by the owned `-include`d header) is refused.
#[test]
fn wp180_fr3_read_only_main_file_reads_owned_guard_u2() {
    let cause = |o: &Output, ok| o.causes.iter().find(|(k, _)| *k == ok).map(|(_, c)| *c);
    let root = wp180_disk_case(
        "wp180-fr3-u2",
        &[
            (
                "own/own.h",
                "#ifndef OWN_H\n#define OWN_H\nnamespace acme { struct T { int v; }; }\n#endif\n",
            ),
            (
                "dep/m.cpp",
                "#ifndef OWN_H\n#include \"../own/own.h\"\n#endif\nint u(acme::T* p) { return p->v; }\n",
            ),
        ],
    );
    let forced = std::fs::canonicalize(root.join("own/own.h")).unwrap();
    let forced = forced.as_os_str().as_encoded_bytes();
    let (out, ok) = wp180_disk_digest(&root, "dep/m.cpp", &[b"-include", forced], |_| {});
    assert_eq!(
        cause(&out, ok),
        Some(Cause::Unsupported("ownership/skipped-group-reads-owned-macro")),
        "U2: {:?}",
        out.causes
    );
}

/// The exact work `Inclusions::from_record` and `digest_unit` take on
/// `main_rel` (`ReadOnly::files`, dependency `dep/`; WP-235: no wall-clock).
fn wp180_fr3_counted(root: &Path, main_rel: &str) -> (u64, slip_digest::DigestWork) {
    use slip_kiln::{ParseOptions, parse_observer_with};
    use slip_model::hash::content_digest;
    use slip_model::keys::{KeyKind, Name, Parent, Rule};
    use slip_model::{Command, FileRef, Language, Observer, Phase};

    let real_root = std::fs::canonicalize(root).unwrap();
    let main_path = root.join(main_rel);
    let src = std::fs::read_to_string(&main_path).unwrap();
    let real_main = std::fs::canonicalize(&main_path).unwrap();
    let real_main = real_main.as_os_str().as_encoded_bytes().to_vec();
    let argv = vec![b"clang++".to_vec(), b"-std=c++20".to_vec(), b"-c".to_vec(), real_main.clone()];
    let command = Command {
        directory: real_root.as_os_str().as_encoded_bytes().to_vec(),
        argv,
        env: Vec::new(),
    };
    let obs = Observer {
        id: command.observer_id(),
        command,
        language: Language::Cxx,
        main: FileRef {
            path: real_main,
            size: src.len() as u64,
            content: content_digest(src.as_bytes()),
        },
        cost_hint: src.len() as u64,
        origins: Vec::new(),
    };
    let table = RuleTable::new(vec![Rule {
        parent: Parent::Root,
        kind: KeyKind::Namespace,
        name: Name::Identifier(b"acme".to_vec()),
        disc: None,
        to_parent: Parent::Root,
        to_name: Name::Identifier(b"legacy".to_vec()),
    }])
    .unwrap();
    let ownership = Ownership {
        owned: vec![real_root.as_os_str().as_encoded_bytes().to_vec()],
        readonly: vec![real_root.join("dep").as_os_str().as_encoded_bytes().to_vec()],
        rebuilt: Vec::new(),
    };
    let mut p_opts = ParseOptions::default();
    p_opts.pp_record = true;
    let (_shard, res) = parse_observer_with(&obs, Phase::Verify, 1, p_opts, |unit| {
        assert_eq!(unit.errors(), 0);
        let inc = unit.inclusions().expect("pp_record");
        let rec = unit.pp_record().expect("pp_record");
        let (again, from_steps) = slip_kiln::inclusions::Inclusions::from_record_counted(
            rec,
            unit.sm(),
            unit.interner(),
            inc.main_file,
        );
        assert_eq!(again.rows.len(), inc.rows.len());
        let subject = |p: &[u8]| p.to_vec();
        let subj_id = |f: slip_kiln::kiln::source::FileId| {
            unit.real_path(f).map_or_else(Vec::new, <[u8]>::to_vec)
        };
        let ro = ReadOnlyFiles::new(Some(&ownership), unit.sm(), &subj_id);
        let d_opts = Options {
            rules: &table,
            read_only: ReadOnly::files(&ro),
            existing: &[],
            existing_local: &[],
            existing_openings: &[],
            detail: Detail::All,
            names: true,
            rule_use: true,
            reach_net: false,
            owned_lists: false,
        };
        let (_out, digest_work) =
            slip_digest::map::digest_unit_counted(unit, &d_opts, &subject).expect("digest");
        (from_steps, digest_work)
    })
    .expect("parse");
    res.expect("ok parse")
}

/// WP-180 fix round 3, MF-C1 (review C cost probes G2, G3): building
/// the inclusions (`Inclusions::from_record`) is O(n log n) in the
/// directives; it was quadratic (38 s at G2 n = 4000). Verified with exact
/// work counters (WP-235).
#[test]
fn wp180_fr3_from_record_is_not_quadratic_g2_g3() {
    use std::fmt::Write as _;
    // G2: n #define / #undef pairs of one macro, then n skipped #ifdef of
    // it (including a skipped `#include` so `macro_walk::run` runs over the
    // full PpStream and `macro_steps > 0`; WP-235 N-8); at n = 4000 and
    // n = 12000 (3x size -> ~3.3x O(n log n), vs 9x O(n^2)).
    let mut g2_steps = Vec::new();
    for n in [4000usize, 12000] {
        let mut g = String::new();
        for _ in 0..n {
            g += "#define ZZX 1\n#undef ZZX\n";
        }
        for i in 0..n {
            let _ = write!(g, "#ifdef ZZX\nint zz_{i};\n#endif\n");
        }
        g += "#ifdef ZZX\n#include \"dep/empty.h\"\n#endif\n";
        let root = wp180_disk_case(
            &format!("wp180-fr3-g2-{n}"),
            &[
                ("dep/empty.h", ""),
                ("dep/gen.h", &g),
                ("main.cpp", "#include \"dep/gen.h\"\nint main() {}\n"),
            ],
        );
        let (from_steps, digest_work) = wp180_fr3_counted(&root, "main.cpp");
        eprintln!("G2 n={n}: from_record={from_steps} steps, digest={digest_work:?}");
        let n64 = n as u64;
        assert!(
            from_steps > 0 && from_steps <= n64 * 256,
            "G2 n={n}: from_record={from_steps} exceeded O(n log n) budget <= {}",
            n64 * 256
        );
        assert!(
            digest_work.macro_steps >= n64 * 3,
            "G2 n={n}: macro_walk must run over the full PpStream (macro_steps={}, expected >= {})",
            digest_work.macro_steps,
            n64 * 3
        );
        assert!(
            digest_work.total() <= n64 * 32,
            "G2 n={n}: digest work {} exceeded linear budget <= {} ({digest_work:?})",
            digest_work.total(),
            n64 * 32
        );
        g2_steps.push((from_steps, digest_work.total(), digest_work.macro_steps));
    }
    assert!(
        g2_steps[1].0 <= g2_steps[0].0 * 5,
        "G2 from_record 4000->12000 grew super-linearly: {} -> {} (expected <= 5x; O(n^2) is ~9x)",
        g2_steps[0].0,
        g2_steps[1].0,
    );
    assert!(
        g2_steps[1].1 <= g2_steps[0].1 * 5,
        "G2 digest 4000->12000 grew super-linearly: {} -> {} (expected <= 5x)",
        g2_steps[0].1,
        g2_steps[1].1,
    );
    assert!(
        g2_steps[1].2 <= g2_steps[0].2 * 5,
        "G2 macro_steps 4000->12000 grew super-linearly: {} -> {} (expected <= 5x)",
        g2_steps[0].2,
        g2_steps[1].2,
    );

    // G3: an X-macro .def included 1000 times, alternately with an
    // optional macro defined.
    let incs = 1000usize;
    let mut m = String::new();
    for i in 0..incs {
        if i % 2 == 0 {
            let _ = writeln!(m, "#define XOPT(x) int x##{i};");
        }
        m += "#include \"dep/x.def\"\n";
    }
    m += "int main() {}\n";
    let root = wp180_disk_case(
        "wp180-fr3-g3",
        &[
            ("dep/x.def", "#ifdef XOPT\nXOPT(a)\n#endif\n#ifdef XNONE\n#endif\n#undef XOPT\n"),
            ("main.cpp", &m),
        ],
    );
    let (from_steps, digest_work) = wp180_fr3_counted(&root, "main.cpp");
    eprintln!("G3 {incs} inclusions: from_record={from_steps} steps, digest={digest_work:?}");
    assert!(
        from_steps > 0 && from_steps <= 250_000,
        "G3: from_record={from_steps} exceeded budget <= 250,000"
    );
    assert!(
        digest_work.total() <= 100_000,
        "G3: digest work {} exceeded budget <= 100,000 ({digest_work:?})",
        digest_work.total()
    );
}

/// Runs `slip_reduce::existing` on a single observer's pre-image `OwnedList`s.
fn enumerate_pre_lists(
    lists: &[slip_model::owned_lists::OwnedList],
    rules: &RuleTable,
    members_only: bool,
) -> slip_reduce::existing::Enumerated {
    let mut sp = slip_reduce::existing::Spaces::new();
    for (i, list) in lists.iter().enumerate() {
        let id = slip_model::hash::content_digest(&i.to_le_bytes());
        sp.add(&id, list).expect("pre-image owned list is valid");
    }
    let amend = slip_reduce::existing::Amend { members_only, ..Default::default() };
    let decided = sp.decide(rules, &amend).expect("decide succeeds");
    let mut sel = slip_reduce::existing::Selected::new();
    for list in lists {
        decided.select(list, &mut sel);
    }
    decided.finish(vec![sel])
}

/// Coverage comparison between hand-written `existing.txt` and generated
/// enumeration over the pre-image's owned lists (WP-172 item 9), as text.
fn compare_existing_coverage(
    lists: &[slip_model::owned_lists::OwnedList],
    hand_ex: &[slip_model::Digest],
    hand_loc: &[slip_model::declared::ExistingLocal],
    gen_ex: &[slip_model::Digest],
    gen_loc: &[slip_model::declared::ExistingLocal],
    pre_recs: &[Record],
    plain_recs: &[Record],
) -> Vec<String> {
    coverage_diffs(lists, hand_ex, hand_loc, gen_ex, gen_loc, pre_recs, plain_recs)
        .into_iter()
        .map(|d| d.text)
        .collect()
}

/// One coverage difference of item 9: its text (`+wide acme::x()`), the key
/// of the entry, and the space that holds it (the space itself for a
/// `-whole`, `-space` or `+space` entry; `None` when no record says).
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct CoverageDiff {
    text: String,
    key: slip_model::Digest,
    space: Option<slip_model::Digest>,
}

/// [`compare_existing_coverage`], with each difference's key and space
/// (WP-172 Stage 2 follow-ups round 2, S1: the per-code checks).
#[allow(clippy::too_many_lines, reason = "compares wide, local, and whole-space coverage")]
fn coverage_diffs(
    lists: &[slip_model::owned_lists::OwnedList],
    hand_ex: &[slip_model::Digest],
    hand_loc: &[slip_model::declared::ExistingLocal],
    gen_ex: &[slip_model::Digest],
    gen_loc: &[slip_model::declared::ExistingLocal],
    pre_recs: &[Record],
    plain_recs: &[Record],
) -> Vec<CoverageDiff> {
    use slip_model::Digest;
    use slip_model::keys::{Name, Parent};
    use std::collections::{BTreeMap, HashMap, HashSet};

    // Build space map and candidate tables from `lists`.
    let mut spaces: HashMap<Digest, (Parent, Name)> = HashMap::new();
    let mut wide_cands: BTreeMap<Digest, (Digest, String)> = BTreeMap::new();
    let mut local_cands: BTreeMap<Digest, (Digest, String, BTreeSet<Vec<u8>>)> = BTreeMap::new();
    let mut space_has_cand: HashSet<Digest> = HashSet::new();

    for list in lists {
        for sp in &list.spaces {
            let sid = sp.space.id();
            spaces.entry(sid).or_insert_with(|| (sp.space.parent, sp.space.name.clone()));
            for e in &sp.wide {
                wide_cands.entry(e.key).or_insert_with(|| (sid, e.name.clone()));
                space_has_cand.insert(sid);
            }
            for e in &sp.local {
                let entry = local_cands
                    .entry(e.key)
                    .or_insert_with(|| (sid, e.name.clone(), BTreeSet::new()));
                entry.2.insert(list.file.clone());
                space_has_cand.insert(sid);
            }
        }
    }

    // Propagate `space_has_cand` up to ancestor spaces.
    let mut space_subtree_has_cand: HashSet<Digest> = space_has_cand.clone();
    for &sid in &space_has_cand {
        let mut cur = sid;
        while let Some(&(Parent::Unit(p), _)) = spaces.get(&cur) {
            space_subtree_has_cand.insert(p);
            cur = p;
        }
    }

    // Helper: is space `sid` listed (directly or through a named ancestor)?
    let space_listed = |sid: Digest, ex: &HashSet<Digest>| -> bool {
        let mut cur = sid;
        loop {
            let Some((parent, name)) = spaces.get(&cur) else { return false };
            if *name != Name::Anonymous && ex.contains(&cur) {
                return true;
            }
            match *parent {
                Parent::Unit(p) => cur = p,
                _ => return false,
            }
        }
    };

    let hand_ex_set: HashSet<Digest> = hand_ex.iter().copied().collect();
    let hand_loc_set: HashSet<(Digest, Vec<u8>)> =
        hand_loc.iter().map(|e| (e.key, e.file.clone())).collect();
    let gen_ex_set: HashSet<Digest> = gen_ex.iter().copied().collect();
    let gen_loc_set: HashSet<(Digest, Vec<u8>)> =
        gen_loc.iter().map(|e| (e.key, e.file.clone())).collect();

    let name_of = |k: Digest| -> String {
        pre_recs
            .iter()
            .chain(plain_recs.iter())
            .find(|r| r.id == k)
            .map_or_else(|| k.to_string()[..16].to_owned(), |r| r.name.clone())
    };
    // The space a record of `k` is keyed under, for an entry no list holds.
    let space_of = |k: Digest| -> Option<Digest> {
        pre_recs.iter().chain(plain_recs.iter()).find(|r| r.id == k).and_then(|r| {
            match r.key.as_ref()?.parent {
                Parent::Unit(p) => Some(p),
                _ => None,
            }
        })
    };
    let diff = |text: String, key: Digest, space: Option<Digest>| CoverageDiff { text, key, space };

    let mut diffs = Vec::new();

    // 1. Pre-image wide candidates.
    for (&k, (sid, name)) in &wide_cands {
        let in_hand = space_listed(*sid, &hand_ex_set) || hand_ex_set.contains(&k);
        let in_gen = space_listed(*sid, &gen_ex_set) || gen_ex_set.contains(&k);
        if in_gen && !in_hand {
            diffs.push(diff(format!("+wide {name}"), k, Some(*sid)));
        } else if in_hand && !in_gen {
            diffs.push(diff(format!("-wide {name}"), k, Some(*sid)));
        }
    }

    // 2. Pre-image local candidates.
    for (&k, (sid, name, files)) in &local_cands {
        let in_hand = space_listed(*sid, &hand_ex_set)
            || files.iter().all(|f| hand_loc_set.contains(&(k, f.clone())));
        let in_gen = space_listed(*sid, &gen_ex_set)
            || files.iter().all(|f| gen_loc_set.contains(&(k, f.clone())));
        if in_gen && !in_hand {
            diffs.push(diff(format!("+local {name}"), k, Some(*sid)));
        } else if in_hand && !in_gen {
            diffs.push(diff(format!("-local {name}"), k, Some(*sid)));
        }
    }

    // 3. Hand entries that cover something outside pre-image candidates (or mismatch class/file).
    for &k in hand_ex {
        if let Some((sid, _)) = wide_cands.get(&k) {
            if !space_listed(*sid, &gen_ex_set) && !gen_ex_set.contains(&k) {
                // Already reported in (1) as `-wide`.
            }
        } else if spaces.contains_key(&k) {
            // Hand lists a space whole: if `gen` did not also list it whole
            // (e.g. W3 expanded it to members because a moved namespace maps to
            // it, or it is empty and omitted), report the whole-space diff.
            if !space_listed(k, &gen_ex_set) {
                if space_subtree_has_cand.contains(&k) {
                    diffs.push(diff(format!("-whole {}", name_of(k)), k, Some(k)));
                } else {
                    diffs.push(diff(format!("-space {}", name_of(k)), k, Some(k)));
                }
            }
        } else {
            // Key not a wide candidate and not a space (e.g. `post` key, local key in
            // `existing`, instantiated friend, or dependency/unopened namespace).
            if !gen_ex_set.contains(&k) {
                diffs.push(diff(format!("-extra-key {}", name_of(k)), k, space_of(k)));
            }
        }
    }
    for gl in hand_loc {
        let covered_by_gen = gen_loc_set.contains(&(gl.key, gl.file.clone()))
            || local_cands.get(&gl.key).is_some_and(|(sid, _, files)| {
                files.contains(&gl.file) && space_listed(*sid, &gen_ex_set)
            });
        if !covered_by_gen {
            let space =
                local_cands.get(&gl.key).map(|(sid, _, _)| *sid).or_else(|| space_of(gl.key));
            diffs.push(diff(
                format!("-extra-local {} @ {}", name_of(gl.key), String::from_utf8_lossy(&gl.file)),
                gl.key,
                space,
            ));
        }
    }

    // 4. Empty whole space in `gen` that `hand` did not list.
    for &k in gen_ex {
        if spaces.contains_key(&k)
            && !space_subtree_has_cand.contains(&k)
            && !space_listed(k, &hand_ex_set)
        {
            diffs.push(diff(format!("+space {}", name_of(k)), k, Some(k)));
        }
    }

    diffs.sort();
    diffs.dedup_by(|a, b| a.text == b.text);
    diffs
}

/// WP-172 item 9: compares the generated enumeration (default and
/// `members_only`) against `existing.txt` across every fixture under
/// `crates/slip_digest/tests/rules/existing/`, verifies each fixture's
/// `enumerate.txt`, and re-runs every `same` fixture with both generated lists
/// in place of `existing.txt` against `expect.txt`.
#[allow(clippy::too_many_lines, reason = "sweeps every rules/existing fixture end-to-end")]
#[test]
fn wp172_item9_enumerate_existing_fixtures() {
    let dirs: Vec<std::path::PathBuf> = common::dirs("rules")
        .into_iter()
        .filter(|d| common::rel(d).starts_with("rules/existing/"))
        .collect();
    assert!(!dirs.is_empty(), "no rules/existing fixtures found");

    let inspect = std::env::var_os("WP172_INSPECT_ITEM9").is_some();
    let mut failures = Vec::new();

    for dir in &dirs {
        let rel = common::rel(dir);
        let res = (|| -> Result<(), String> {
            let own = match (readonly_of(dir)?, rebuilt_of(dir)?) {
                (None, None) => Own::All,
                (Some(ro), None) => Own::Listed(ro),
                (ro, Some(rb)) => Own::Rebuilt { readonly: ro.unwrap_or_default(), rebuilt: rb },
            };
            let exp = expected(dir, "expect.txt")?;
            let lines = lines_of(dir)?;

            // Side A: pre-image records, digests, and owned lists under `own`.
            let (pre_recs, pre_digested, pre_lists) =
                common::with_side(dir, Side::A, |input| -> Result<_, String> {
                    let empty = RuleTable::empty();
                    let pre_recs = records(input, &empty, ReadOnly::EVERY_FILE, &[], &[], &[])?;
                    let pre_dig = common::digested(digest_under(
                        input,
                        &empty,
                        ReadOnly::EVERY_FILE,
                        &[],
                        &[],
                    ));
                    let pre_out = with_own(input, &own, |ro| {
                        slip_digest::digest(
                            input,
                            &Options {
                                rules: &empty,
                                read_only: ro,
                                existing: &[],
                                existing_local: &[],
                                existing_openings: &[],
                                detail: Detail::All,
                                names: false,
                                rule_use: false,
                                reach_net: false,
                                owned_lists: true,
                            },
                        )
                    });
                    Ok((pre_recs, pre_dig, pre_out.owned_lists))
                })??;

            // Side B: resolve table & `existing.txt`, enumerate, compare, and re-run if `same`.
            common::with_side(dir, Side::B, |input| -> Result<(), String> {
                let plain =
                    records(input, &RuleTable::empty(), ReadOnly::EVERY_FILE, &[], &[], &[])?;
                let t = table(&lines, &pre_recs, &plain)?;
                let (hand_ex, hand_loc) = existing_of(dir, &pre_recs, &plain)?;

                let gen_def = enumerate_pre_lists(&pre_lists, &t.table, false);
                let gen_mem = enumerate_pre_lists(&pre_lists, &t.table, true);

                // Invariant: default and members-only must cover identical pre-image candidates.
                let def_vs_mem = compare_existing_coverage(
                    &pre_lists,
                    &gen_mem.existing,
                    &gen_mem.existing_local,
                    &gen_def.existing,
                    &gen_def.existing_local,
                    &pre_recs,
                    &plain,
                );
                // Only empty opened whole spaces can differ between default and members-only.
                let non_empty_space_diffs: Vec<&String> =
                    def_vs_mem.iter().filter(|d| !d.starts_with("+space ")).collect();
                if !non_empty_space_diffs.is_empty() {
                    return Err(format!(
                        "default vs members-only disagreed on candidates: {non_empty_space_diffs:?}"
                    ));
                }

                let cov = coverage_diffs(
                    &pre_lists,
                    &hand_ex,
                    &hand_loc,
                    &gen_def.existing,
                    &gen_def.existing_local,
                    &pre_recs,
                    &plain,
                );
                let diffs: Vec<String> = cov.iter().map(|d| d.text.clone()).collect();

                if inspect {
                    if diffs.is_empty() {
                        eprintln!("ITEM9 SAME: {rel}");
                    } else {
                        eprintln!("ITEM9 DIFFERS: {rel} -> {}", diffs.join("; "));
                    }
                    return Ok(());
                }

                let enum_path = dir.join("enumerate.txt");
                let enum_text = std::fs::read_to_string(&enum_path)
                    .map_err(|e| format!("missing enumerate.txt ({e}); actual diffs: {diffs:?}"))?;
                let parsed = parse_enumerate_txt(&enum_text)?;
                validate_enumerate_expect(&parsed, &diffs)?;
                // Round 2, S1: each fixture is tied to its one code.
                match &parsed {
                    EnumerateExpect::Differs { code, .. } => {
                        let sp = Item9Spaces::new(
                            &pre_lists,
                            &pre_recs,
                            &plain,
                            &t.table,
                            hand_ex.is_empty() && hand_loc.is_empty(),
                        );
                        item9_check_code(&rel, code, &cov, &sp)?;
                    }
                    EnumerateExpect::Same => {
                        if let Some(c) = item9_table_code(&rel) {
                            return Err(format!(
                                "enumerate.txt says `same`, but ITEM9_FIXTURE_CODES gives `{c}`"
                            ));
                        }
                    }
                }
                if matches!(parsed, EnumerateExpect::Same) {
                    // Re-run Side B with `gen_def` in place of `existing.txt`, and
                    // also with `gen_mem` whenever no empty-opened whole space was
                    // omitted by `--members-only` (W6).
                    let mut modes = vec![(
                        "default",
                        gen_def.existing.as_slice(),
                        gen_def.existing_local.as_slice(),
                        gen_def.existing_openings.as_slice(),
                    )];
                    if def_vs_mem.is_empty() {
                        modes.push((
                            "members-only",
                            gen_mem.existing.as_slice(),
                            gen_mem.existing_local.as_slice(),
                            gen_mem.existing_openings.as_slice(),
                        ));
                    }
                    for (mode, ex, ex_loc, ex_open) in modes {
                        with_own(input, &own, |ro| -> Result<(), String> {
                            let recs = records(input, &t.table, ro, ex, ex_loc, ex_open)
                                .map_err(|e| format!("{mode}: records: {e}"))?;
                            let kept = kept_keys(&kept_names(dir), &recs)?;
                            let out = slip_digest::digest_kept(
                                input,
                                &Options {
                                    rules: &t.table,
                                    read_only: ro,
                                    existing: ex,
                                    existing_local: ex_loc,
                                    existing_openings: ex_open,
                                    detail: Detail::All,
                                    names: true,
                                    rule_use: true,
                                    reach_net: false,
                                    owned_lists: false,
                                },
                                &kept,
                            );
                            let post_dig = common::digested(out);
                            judge(&exp, &pre_digested, &post_dig)
                                .map_err(|e| format!("{mode}: expect.txt mismatch:\n{e}"))?;
                            for c in &exp.uses {
                                let got = rule_use(&post_dig.output, &t, c.line)?;
                                if got != *c {
                                    return Err(format!(
                                        "{mode}: rule {} use mismatch: got {got:?}, want {c:?}",
                                        c.line
                                    ));
                                }
                            }
                            Ok(())
                        })?;
                    }
                }
                Ok(())
            })?
        })();
        if let Err(e) = res {
            failures.push(format!("{rel}: {e}"));
        }
    }

    // Round 2, S1: no entry of ITEM9_FIXTURE_CODES is stale.
    for (f, c) in ITEM9_FIXTURE_CODES {
        let dir = dirs.iter().find(|d| common::rel(d) == format!("rules/existing/{f}"));
        let first = dir
            .and_then(|d| std::fs::read_to_string(d.join("enumerate.txt")).ok())
            .and_then(|t| t.lines().next().map(str::to_owned));
        if first
            .as_deref()
            .and_then(|l| l.strip_prefix("differs: "))
            .and_then(|r| r.split_whitespace().next())
            != Some(*c)
        {
            failures.push(format!("ITEM9_FIXTURE_CODES: {f} is not a `differs: {c}` fixture"));
        }
    }

    assert!(
        failures.is_empty(),
        "{} of {} rules/existing fixtures failed item 9:\n\n{}",
        failures.len(),
        dirs.len(),
        failures.join("\n\n")
    );
}

/// Exact allowed reason codes for `differs: <code> <free text>` in
/// `rules/existing/*/enumerate.txt` (`docs/wp/WP-172.md`, "Stage 2 merge").
const ITEM9_ALLOWED_DIFFERS_CODES: &[&str] = &[
    // Item 9's own:
    "unlisted",
    "moved-listed-by-mistake",
    "local-entry-wrong-file",
    "file-entry-does-not-cover-external",
    "key-entry-does-not-cover-local",
    "whole-namespace-empty",
    "whole-namespace-receives-moved",
    // Approved fixture artifacts:
    "deliberately-wrong",
    "mock-other-observer",
    "dummy-entry",
    "no-namespace-rule",
    "hand-lists-unmoved-space",
    "hand-lists-non-candidate",
    // Package limit (round 2, S1; `spec/verify.md` §2.1 limit 9): a member
    // of a produced space (a chained source, or a partially flattened
    // namespace) that stays; the enumeration cannot know it stays.
    "produced-space-member-stays",
];

#[derive(Debug, PartialEq, Eq)]
enum EnumerateExpect {
    Same,
    Differs { code: String, diffs: Vec<String> },
}

fn parse_enumerate_txt(text: &str) -> Result<EnumerateExpect, String> {
    let non_empty: Vec<&str> =
        text.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#')).collect();
    if non_empty.is_empty() {
        return Err("enumerate.txt is empty".into());
    }
    let first = non_empty[0];
    if first == "same" {
        if non_empty.len() > 1 {
            return Err(format!(
                "enumerate.txt says `same`, but has trailing lines: {:?}",
                &non_empty[1..]
            ));
        }
        return Ok(EnumerateExpect::Same);
    }
    let Some(rest) = first.strip_prefix("differs: ") else {
        return Err(format!(
            "enumerate.txt first line must be `same` or `differs: <code> <reason>`, got `{first}`"
        ));
    };
    let rest = rest.trim();
    if rest.is_empty() {
        return Err("enumerate.txt `differs:` is missing a reason code".into());
    }
    let mut parts = rest.split_whitespace();
    let code = parts.next().unwrap_or("");
    if !ITEM9_ALLOWED_DIFFERS_CODES.contains(&code) {
        return Err(format!(
            "enumerate.txt uses disallowed reason code `{code}` (allowed: {})",
            ITEM9_ALLOWED_DIFFERS_CODES.join(", ")
        ));
    }
    if parts.next().is_none() {
        return Err(format!("enumerate.txt `differs: {code}` is missing a reason description"));
    }
    let diffs: Vec<String> = non_empty[1..].iter().map(|s| (*s).to_owned()).collect();
    if diffs.is_empty() {
        return Err(format!(
            "enumerate.txt says `differs: {code}`, but lists no differing entries"
        ));
    }
    Ok(EnumerateExpect::Differs { code: code.to_owned(), diffs })
}

fn validate_enumerate_expect(expect: &EnumerateExpect, diffs: &[String]) -> Result<(), String> {
    match expect {
        EnumerateExpect::Same => {
            if !diffs.is_empty() {
                return Err(format!("enumerate.txt says `same`, but coverage differs: {diffs:?}"));
            }
            Ok(())
        }
        EnumerateExpect::Differs { code, diffs: want_diffs } => {
            if diffs.is_empty() {
                return Err(format!(
                    "enumerate.txt says `differs: {code}`, but coverage is `same`"
                ));
            }
            if want_diffs != diffs {
                return Err(format!(
                    "enumerate.txt differs list mismatch:\n  got:  {diffs:?}\n  want: {want_diffs:?}"
                ));
            }
            Ok(())
        }
    }
}

/// WP-172 Stage 2 follow-up (review M1): adversarial validation of Item 9's
/// `enumerate.txt` parser and reason-code allow-list (kills `M-reason`).
#[test]
fn wp172_item9_enumerate_txt_validation() {
    // Valid `same` (with comments & blank lines).
    assert_eq!(parse_enumerate_txt("# note\n\nsame\n").unwrap(), EnumerateExpect::Same);
    validate_enumerate_expect(&EnumerateExpect::Same, &[]).unwrap();

    // Every single approved code is accepted.
    for &code in ITEM9_ALLOWED_DIFFERS_CODES {
        let txt = format!("differs: {code} free text explanation\n+wide acme::x()\n");
        let parsed = parse_enumerate_txt(&txt).unwrap_or_else(|e| panic!("code `{code}`: {e}"));
        assert_eq!(
            parsed,
            EnumerateExpect::Differs {
                code: code.to_owned(),
                diffs: vec!["+wide acme::x()".to_owned()],
            }
        );
        validate_enumerate_expect(&parsed, &["+wide acme::x()".to_owned()]).unwrap();
    }

    // Bug class 1 adversarial variants — EVERY ONE must be rejected:
    // 1. Unknown / unapproved reason codes.
    let err =
        parse_enumerate_txt("differs: made-up-reason free text\n+wide acme::x()\n").unwrap_err();
    assert!(err.contains("disallowed reason code"), "{err}");
    let err =
        parse_enumerate_txt("differs: chained-rule-workaround foo\n+wide acme::z()\n").unwrap_err();
    assert!(err.contains("disallowed reason code"), "{err}");
    // Free-text-only line without a leading code (old pre-followup style).
    let err =
        parse_enumerate_txt("differs: chained rule moves acme::z() to modern\n+wide acme::z()\n")
            .unwrap_err();
    assert!(err.contains("disallowed reason code"), "{err}");

    // 2. Empty or missing reason code.
    let err = parse_enumerate_txt("differs: \n+wide acme::x()\n").unwrap_err();
    assert!(err.contains("missing a reason code") || err.contains("first line"), "{err}");
    let err = parse_enumerate_txt("differs:\n+wide acme::x()\n").unwrap_err();
    assert!(err.contains("first line"), "{err}");
    let err = parse_enumerate_txt("differs:unlisted foo\n+wide acme::x()\n").unwrap_err();
    assert!(err.contains("first line"), "{err}");
    let err = parse_enumerate_txt("   \n# only comments\n").unwrap_err();
    assert!(err.contains("empty"), "{err}");

    // 2b. Reason code without free-text description.
    let err = parse_enumerate_txt("differs: unlisted\n+wide acme::x()\n").unwrap_err();
    assert!(err.contains("missing a reason description"), "{err}");

    // 3. `same` with trailing junk on same line or extra lines below.
    let err = parse_enumerate_txt("same extra-junk\n").unwrap_err();
    assert!(err.contains("first line"), "{err}");
    let err = parse_enumerate_txt("same\n+wide acme::x()\n").unwrap_err();
    assert!(err.contains("trailing lines"), "{err}");

    // 4. `differs` with no entry list.
    let err = parse_enumerate_txt("differs: unlisted no entries listed\n").unwrap_err();
    assert!(err.contains("no differing entries"), "{err}");

    // 5. `differs` whose generated coverage actually matches (`same`), and `same` that differs.
    let exp_diff = parse_enumerate_txt("differs: unlisted x\n+wide acme::x()\n").unwrap();
    let err = validate_enumerate_expect(&exp_diff, &[]).unwrap_err();
    assert!(err.contains("coverage is `same`"), "{err}");
    let err = validate_enumerate_expect(&EnumerateExpect::Same, &["+wide acme::x()".to_owned()])
        .unwrap_err();
    assert!(err.contains("coverage differs"), "{err}");
}

/// Each `differs` fixture of `rules/existing/` and the one reason code it
/// carries (WP-172 Stage 2 follow-ups round 2, S1). A fixture not in this
/// table must be `same`; a code other than its entry is refused, whatever
/// the allow-list says; an entry with no `differs` fixture is stale.
const ITEM9_FIXTURE_CODES: &[(&str, &str)] = &[
    ("block-extern-in-existing-template", "deliberately-wrong"),
    ("chained-existing-left", "produced-space-member-stays"),
    ("chained-existing-left-kept", "produced-space-member-stays"),
    ("collision-observer-moved", "mock-other-observer"),
    ("dep-opened-nested-existing-left", "hand-lists-unmoved-space"),
    ("file-entry-does-not-cover-external", "file-entry-does-not-cover-external"),
    ("guard-explicit-specialisation-friend-unlisted", "deliberately-wrong"),
    ("guard-friend-redeclared-in-moved-opening-unlisted", "deliberately-wrong"),
    ("guard-moved-template-listed-from-other-observer", "mock-other-observer"),
    ("hidden-friend-of-existing-template-instances-listed", "hand-lists-non-candidate"),
    ("key-entry-does-not-cover-local", "key-entry-does-not-cover-local"),
    ("local-entry-wrong-file", "local-entry-wrong-file"),
    ("local-redecl-two-files", "deliberately-wrong"),
    ("moved-listed-by-mistake", "moved-listed-by-mistake"),
    ("new-psms-local-simple", "produced-space-member-stays"),
    ("new-psms-mixed", "produced-space-member-stays"),
    ("new-psms-moved-twin", "produced-space-member-stays"),
    ("new-psms-nested-whole", "produced-space-member-stays"),
    ("new-psms-unnamed-ns", "produced-space-member-stays"),
    ("out-of-line-existing-class-lexical-change", "hand-lists-unmoved-space"),
    ("out-of-line-lexical-existing-class-moves", "no-namespace-rule"),
    ("probe-abort-dep-opened-no-existing-in-ns", "dummy-entry"),
    ("probe-abort-enclosing-depends", "dummy-entry"),
    ("probe-abort-enclosing-holds0-r2", "dummy-entry"),
    ("probe-abort-existing-local-depends", "dummy-entry"),
    ("probe-abort-holds0-clean-r2", "produced-space-member-stays"),
    ("probe-abort-holds0-r2", "dummy-entry"),
    ("probe-abort-stays-only", "dummy-entry"),
    ("psms-whole-acme-receives", "produced-space-member-stays"),
    ("psms-whole-chained-receives", "produced-space-member-stays"),
    ("psms-whole-deep-post-desc-receives", "produced-space-member-stays"),
    ("psms-whole-desc-receives", "produced-space-member-stays"),
    ("psms-whole-empty-sub", "whole-namespace-empty"),
    ("psms-whole-entity-into-sub", "produced-space-member-stays"),
    ("psms-whole-flatten-into-desc", "produced-space-member-stays"),
    ("psms-whole-reset-desc", "produced-space-member-stays"),
    ("psms-whole-sibling-receives", "produced-space-member-stays"),
    ("psms-whole-strict-desc-receives", "produced-space-member-stays"),
    ("psms-whole-sub-receives-moved", "produced-space-member-stays"),
    ("r2-part-on-staying-namespace", "hand-lists-unmoved-space"),
    ("rebuilt-existing-left", "produced-space-member-stays"),
    ("static-one-name-two-observers-moved", "mock-other-observer"),
    ("unlisted", "unlisted"),
    ("unnamed-namespace-not-listed-directly", "deliberately-wrong"),
    ("unnamed-namespace-one-name-two-observers-moved", "mock-other-observer"),
    ("whole-namespace-dep-opened-dep-only", "whole-namespace-empty"),
    ("whole-namespace-dep-opened-receives-moved", "whole-namespace-receives-moved"),
    ("whole-namespace-empty-blocks-r2", "hand-lists-unmoved-space"),
    ("whole-namespace-receives-moved", "whole-namespace-receives-moved"),
];

/// The code [`ITEM9_FIXTURE_CODES`] gives the fixture `rel`
/// (`rules/existing/<name>`), if any.
fn item9_table_code(rel: &str) -> Option<&'static str> {
    let name = rel.rsplit('/').next().unwrap_or(rel);
    ITEM9_FIXTURE_CODES.iter().find(|(f, _)| *f == name).map(|(_, c)| *c)
}

/// What the per-code checks need of the enumeration's spaces and pre/post
/// records: each space's key (from the lists and pre-image records), all known
/// pre/post keys for mapping through `table`, pre/post unit presence and moved
/// targets, pre-image candidates, `m(n)` and `matched(n)` as
/// `slip_reduce::existing` computes them, and the produced keys of the table
/// (`docs/wp/WP-172.md` item 7; WP-172 Stage 2 follow-ups round 3, SF1).
#[derive(Clone)]
struct Item9Spaces {
    pre_spaces: std::collections::HashMap<slip_model::Digest, slip_model::keys::Key>,
    all_keys: std::collections::HashMap<slip_model::Digest, slip_model::keys::Key>,
    pre_keys: std::collections::HashSet<slip_model::Digest>,
    post_keys: std::collections::HashSet<slip_model::Digest>,
    post_moved_from: std::collections::HashSet<slip_model::Digest>,
    pre_candidates: std::collections::HashMap<slip_model::Digest, slip_model::Digest>,
    space_candidates: std::collections::HashMap<slip_model::Digest, Vec<slip_model::Digest>>,
    local_cand_files: std::collections::HashMap<
        (slip_model::Digest, slip_model::Digest),
        std::collections::HashSet<Vec<u8>>,
    >,
    pre_list_files: std::collections::HashSet<Vec<u8>>,
    produced: std::collections::HashSet<slip_model::Digest>,
    hand_empty: bool,
    table: RuleTable,
}

impl Item9Spaces {
    fn new(
        lists: &[slip_model::owned_lists::OwnedList],
        pre_recs: &[Record],
        plain_recs: &[Record],
        table: &RuleTable,
        hand_empty: bool,
    ) -> Item9Spaces {
        use slip_model::keys::{Key, KeyKind};
        let mut pre_spaces = std::collections::HashMap::new();
        let mut all_keys = std::collections::HashMap::new();
        let mut pre_keys = std::collections::HashSet::new();
        let mut post_keys = std::collections::HashSet::new();
        let mut pre_candidates = std::collections::HashMap::new();
        let mut space_candidates: std::collections::HashMap<
            slip_model::Digest,
            Vec<slip_model::Digest>,
        > = std::collections::HashMap::new();
        let mut local_cand_files: std::collections::HashMap<
            (slip_model::Digest, slip_model::Digest),
            std::collections::HashSet<Vec<u8>>,
        > = std::collections::HashMap::new();
        let mut pre_list_files = std::collections::HashSet::new();

        for r in pre_recs {
            pre_keys.insert(r.id);
            if let Some(k) = r.key.as_ref() {
                all_keys.insert(r.id, k.clone());
                if k.kind == KeyKind::Namespace {
                    pre_spaces.insert(r.id, k.clone());
                }
            }
        }
        for r in plain_recs {
            post_keys.insert(r.id);
            if let Some(k) = r.key.as_ref() {
                all_keys.entry(r.id).or_insert_with(|| k.clone());
            }
        }
        for list in lists {
            pre_list_files.insert(list.file.clone());
            for sp in &list.spaces {
                let sid = sp.space.id();
                pre_spaces.insert(sid, sp.space.clone());
                all_keys.insert(sid, sp.space.clone());
                for e in sp.wide.iter().chain(sp.local.iter()) {
                    if pre_candidates.insert(e.key, sid).is_none() {
                        space_candidates.entry(sid).or_default().push(e.key);
                    }
                }
                for e in &sp.local {
                    local_cand_files.entry((sid, e.key)).or_default().insert(list.file.clone());
                }
            }
        }
        let produced = table
            .rules()
            .iter()
            .map(|r| {
                Key { kind: r.kind, parent: r.to_parent, name: r.to_name.clone(), disc: r.disc }
                    .id()
            })
            .collect();
        let mut sp = Item9Spaces {
            pre_spaces,
            all_keys,
            pre_keys,
            post_keys,
            post_moved_from: std::collections::HashSet::new(),
            pre_candidates,
            space_candidates,
            local_cand_files,
            pre_list_files,
            produced,
            hand_empty,
            table: table.clone(),
        };
        let mut moved_from = std::collections::HashSet::new();
        for r in plain_recs {
            if let Some((mapped_id, _)) = sp.map_key(r.id)
                && mapped_id != r.id
            {
                moved_from.insert(mapped_id);
            }
        }
        sp.post_moved_from = moved_from;
        sp
    }

    /// Maps any known key (pre or post) through `table`, returning
    /// `(id of m(k), matched(k))`.
    fn map_key(&self, id: slip_model::Digest) -> Option<(slip_model::Digest, bool)> {
        use slip_model::keys::{Key, Parent};
        let key = self.all_keys.get(&id)?;
        let parent = match key.parent {
            Parent::Unit(p) => Parent::Unit(self.map_key(p)?.0),
            other => other,
        };
        let (k, rule) = self.table.map_traced(Key { parent, ..key.clone() });
        Some((k.id(), rule.is_some()))
    }

    /// `(id of m(n), matched(n))`, or `None` for a space no pre-image key is known of.
    fn mapped(&self, sid: slip_model::Digest) -> Option<(slip_model::Digest, bool)> {
        if !self.pre_spaces.contains_key(&sid) {
            return None;
        }
        self.map_key(sid)
    }

    /// `moved(n)`: the id of `m(n)` is not `n`'s.
    fn moved(&self, sid: slip_model::Digest) -> Option<bool> {
        Some(self.mapped(sid)?.0 != sid)
    }

    /// Whether `n` is in a produced space's scope: its own key is produced,
    /// or its parent's is in scope and `n` is not itself a rule's target
    /// (the reset of `spec/verify.md` §2.3).
    fn produced_scope(&self, sid: slip_model::Digest) -> Option<bool> {
        use slip_model::keys::Parent;
        if self.produced.contains(&sid) {
            return Some(true);
        }
        let (_, matched) = self.mapped(sid)?;
        if matched {
            return Some(false);
        }
        match self.pre_spaces.get(&sid)?.parent {
            Parent::Unit(p) => self.produced_scope(p),
            _ => Some(false),
        }
    }

    /// Whether pre-image entity `key` actually stays at its unmapped key in
    /// the post-image (present in post-image `plain_recs` and not mapped from
    /// a distinct moved post-image entity; SF1(b)).
    fn member_stays(&self, key: slip_model::Digest) -> bool {
        self.post_keys.contains(&key) && !self.post_moved_from.contains(&key)
    }

    /// Every `(space_id, candidate_key)` in `root` or any descendant space
    /// beneath `root` (WP-172 Stage 2 follow-ups round 4, SF1).
    fn subtree_candidates(
        &self,
        root: slip_model::Digest,
    ) -> Vec<(slip_model::Digest, slip_model::Digest)> {
        let mut out = Vec::new();
        for (&sid, cands) in &self.space_candidates {
            if self.is_in_subtree(sid, root) {
                for &c in cands {
                    out.push((sid, c));
                }
            }
        }
        out
    }

    /// Whether `cur` is `root` or lies strictly beneath `root` in the key
    /// parent chain across both pre-image and post-image keys.
    fn is_in_subtree(&self, mut cur: slip_model::Digest, root: slip_model::Digest) -> bool {
        use slip_model::keys::Parent;
        for _ in 0..4096 {
            if cur == root {
                return true;
            }
            match self.all_keys.get(&cur).map(|k| k.parent) {
                Some(Parent::Unit(p)) => cur = p,
                _ => return false,
            }
        }
        false
    }

    /// Whether space `sid` (pre-image or post-image) receives a moved space
    /// (`m(sid) != sid` and `m(sid)` is a pre-image space; W3).
    fn space_receives_moved(&self, sid: slip_model::Digest) -> bool {
        self.map_key(sid).is_some_and(|(m, _)| m != sid && self.pre_spaces.contains_key(&m))
    }

    /// Every strict descendant namespace (`sid != root`) under `root` across
    /// both pre-image and post-image keys.
    fn strict_descendant_spaces(&self, root: slip_model::Digest) -> Vec<slip_model::Digest> {
        use slip_model::keys::KeyKind;
        self.all_keys
            .iter()
            .filter(|&(&sid, k)| {
                sid != root && k.kind == KeyKind::Namespace && self.is_in_subtree(sid, root)
            })
            .map(|(&sid, _)| sid)
            .collect()
    }

    /// Whether any non-namespace rule targets a space `d` in `root`'s subtree
    /// (`root` included), i.e., a moved entity arrives inside `root` (W4).
    fn subtree_receives_moved_entity_rule(&self, root: slip_model::Digest) -> bool {
        use slip_model::keys::{KeyKind, Parent};
        let mut subtree_targets = std::collections::HashSet::new();
        let mut spaces = self.strict_descendant_spaces(root);
        spaces.push(root);
        for sid in spaces {
            subtree_targets.insert(sid);
            if let Some((m, _)) = self.map_key(sid) {
                subtree_targets.insert(m);
            }
        }
        self.table.rules().iter().any(|r| {
            r.kind != KeyKind::Namespace
                && matches!(r.parent, Parent::Unit(p) if subtree_targets.contains(&p))
        })
    }
}

/// The per-code semantic check of item 9 (WP-172 Stage 2 follow-ups rounds 2
/// and 3, S1 / SF1): does `code` describe these coverage differences? Every
/// code has a strict, mutually exclusive structural check so each code rejects
/// every other code's fixtures (enforced by
/// [`wp172_item9_code_matrix_is_strictly_diagonal`]).
#[allow(clippy::too_many_lines, reason = "one mutually exclusive arm per reason code")]
fn item9_code_semantics(
    code: &str,
    diffs: &[CoverageDiff],
    sp: &Item9Spaces,
) -> Result<(), String> {
    use slip_model::keys::{KeyKind, Name};
    if diffs.is_empty() {
        return Err(format!("`{code}` needs at least one coverage difference"));
    }
    let has_ns_rule = sp.table.rules().iter().any(|r| r.kind == KeyKind::Namespace);
    let kind = |d: &CoverageDiff| d.text.split_whitespace().next().unwrap_or("").to_owned();
    let all = |what: &str, ok: &dyn Fn(&CoverageDiff) -> Result<(), String>| {
        for d in diffs {
            ok(d).map_err(|e| format!("`{code}` needs {what}; `{}` {e}", d.text))?;
        }
        Ok(())
    };
    let space = |d: &CoverageDiff| d.space.ok_or_else(|| "has no known space".to_owned());
    let unmoved = |d: &CoverageDiff| -> Result<slip_model::Digest, String> {
        let n = space(d)?;
        match sp.moved(n) {
            Some(false) => Ok(n),
            Some(true) => Err("is in a space n with m(n) != n".to_owned()),
            None => Err("is in a space of unknown key".to_owned()),
        }
    };
    let hand_only = |d: &CoverageDiff| -> Result<(), String> {
        if d.text.starts_with('-') { Ok(()) } else { Err("is not a hand-only entry".to_owned()) }
    };
    let extra = |d: &CoverageDiff| -> Result<(), String> {
        if matches!(kind(d).as_str(), "-extra-key" | "-extra-local") {
            Ok(())
        } else {
            Err("is not an entry outside the candidates".to_owned())
        }
    };
    let post_mapped_src =
        |d: &CoverageDiff| -> Result<(slip_model::Digest, slip_model::Digest), String> {
            if sp.pre_keys.contains(&d.key) {
                return Err("exists in the pre-image (not a `post` key)".to_owned());
            }
            if !sp.post_keys.contains(&d.key) {
                return Err("does not exist in the post-image".to_owned());
            }
            let Some((pre_id, _)) = sp.map_key(d.key) else {
                return Err("cannot be mapped through the rule table".to_owned());
            };
            if pre_id == d.key {
                return Err("does not map to a distinct pre-image key".to_owned());
            }
            let Some(&src_sp) = sp.pre_candidates.get(&pre_id) else {
                return Err("does not map to a pre-image owned candidate".to_owned());
            };
            Ok((pre_id, src_sp))
        };
    match code {
        "unlisted" => {
            if !sp.hand_empty {
                return Err(format!(
                    "`{code}` needs no hand `existing.txt` entries (partial omission is `deliberately-wrong`)"
                ));
            }
            all("every entry generated, none by hand", &|d| {
                if d.text.starts_with('+') { Ok(()) } else { Err("is a hand entry".to_owned()) }
            })
        }
        "hand-lists-unmoved-space" => {
            if !has_ns_rule {
                return Err(format!("`{code}` needs at least one namespace rule"));
            }
            all(
                "every entry a hand-only one in an unmoved rule-source space (m(n) = n, in produced scope)",
                &|d| {
                    hand_only(d)?;
                    let n = unmoved(d)?;
                    if sp.produced_scope(n) != Some(true) {
                        return Err(
                            "is in an unrelated unmoved space (not in any produced scope; `dummy-entry`)"
                                .to_owned(),
                        );
                    }
                    Ok(())
                },
            )
        }
        "produced-space-member-stays" => all(
            "every entry a staying hand-only member (or whole staying space) of a moved space in a produced space's scope",
            &|d| match kind(d).as_str() {
                "-wide" | "-local" => {
                    let n = space(d)?;
                    if sp.moved(n) != Some(true) {
                        return Err("is in a space n with m(n) = n".to_owned());
                    }
                    if sp.produced_scope(n) != Some(true) {
                        return Err("is in a space no rule produces (nor one above it)".to_owned());
                    }
                    if !sp.member_stays(d.key) {
                        return Err(
                            "does not stay at its pre-image key in the post-image".to_owned()
                        );
                    }
                    if kind(d) == "-local" && !sp.local_cand_files.contains_key(&(n, d.key)) {
                        return Err("is not a local candidate of its space".to_owned());
                    }
                    Ok(())
                }
                "-extra-local" => {
                    let n = space(d)?;
                    if !diffs
                        .iter()
                        .any(|o| kind(o) == "-local" && o.key == d.key && o.space == Some(n))
                    {
                        return Err(
                            "is a hand `-extra-local` without a paired `-local` of the same space"
                                .to_owned(),
                        );
                    }
                    let Some(files) = sp.local_cand_files.get(&(n, d.key)) else {
                        return Err("is not a local candidate of its space".to_owned());
                    };
                    if !d.text.rsplit_once(" @ ").is_some_and(|(_, f)| files.contains(f.as_bytes()))
                    {
                        return Err(
                            "names a file where the local candidate is not declared".to_owned()
                        );
                    }
                    if sp.moved(n) != Some(true) {
                        return Err("is in a space n with m(n) = n".to_owned());
                    }
                    if sp.produced_scope(n) != Some(true) {
                        return Err("is in a space no rule produces (nor one above it)".to_owned());
                    }
                    if !sp.member_stays(d.key) {
                        return Err(
                            "does not stay at its pre-image key in the post-image".to_owned()
                        );
                    }
                    Ok(())
                }
                "-whole" => {
                    let s = d.key;
                    if d.space != Some(s) {
                        return Err("has a mismatched whole-space key".to_owned());
                    }
                    if !sp
                        .pre_spaces
                        .get(&s)
                        .is_some_and(|k| k.kind == KeyKind::Namespace && k.name != Name::Anonymous)
                    {
                        return Err("is not a named pre-image namespace".to_owned());
                    }
                    if sp.moved(s) != Some(true) {
                        return Err("is a space s with m(s) = s".to_owned());
                    }
                    if sp.produced_scope(s) != Some(true) {
                        return Err("is a space no rule produces (nor one above it)".to_owned());
                    }
                    let cands = sp.subtree_candidates(s);
                    if cands.is_empty() {
                        return Err("is a space with no pre-image candidates".to_owned());
                    }
                    if !cands.iter().all(|&(sid, _)| sp.produced_scope(sid) == Some(true)) {
                        return Err(
                            "encloses a space outside the produced space's scope".to_owned()
                        );
                    }
                    if !cands.iter().all(|&(_, c)| sp.member_stays(c)) {
                        return Err(
                            "is a space with a candidate that does not stay at its pre-image key in the post-image"
                                .to_owned(),
                        );
                    }
                    if sp.space_receives_moved(s) {
                        return Err("receives a moved space (W3)".to_owned());
                    }
                    if sp
                        .strict_descendant_spaces(s)
                        .into_iter()
                        .any(|sid| sp.space_receives_moved(sid))
                    {
                        return Err("encloses a descendant space that receives a moved space (W3)"
                            .to_owned());
                    }
                    if sp.subtree_receives_moved_entity_rule(s) {
                        return Err("receives a moved entity into its subtree (W4)".to_owned());
                    }
                    Ok(())
                }
                _ => Err("is not a hand-only member or staying whole-space entry".to_owned()),
            },
        ),
        "dummy-entry" => {
            if !has_ns_rule {
                return Err(format!("`{code}` needs at least one namespace rule"));
            }
            all(
                "every entry a hand-only one in an unrelated unmoved space (m(n) = n, outside produced scope)",
                &|d| {
                    hand_only(d)?;
                    let n = unmoved(d)?;
                    if sp.produced_scope(n) != Some(false) {
                        return Err(
                            "is in a rule-source space (`hand-lists-unmoved-space`)".to_owned()
                        );
                    }
                    Ok(())
                },
            )
        }
        "hand-lists-non-candidate" => {
            if !has_ns_rule {
                return Err(format!("`{code}` needs at least one namespace rule"));
            }
            all(
                "every entry a hand extra entry for a pre-image non-namespace non-candidate",
                &|d| {
                    extra(d)?;
                    if !sp.pre_keys.contains(&d.key) {
                        return Err("does not exist in the pre-image".to_owned());
                    }
                    if sp.pre_spaces.contains_key(&d.key) {
                        return Err("is a namespace (`whole-namespace-empty`)".to_owned());
                    }
                    if sp.pre_candidates.contains_key(&d.key) {
                        return Err("is a pre-image owned candidate".to_owned());
                    }
                    Ok(())
                },
            )
        }
        "moved-listed-by-mistake" => {
            let mut listed_pre = std::collections::HashSet::new();
            let mut checked = Vec::with_capacity(diffs.len());
            for d in diffs {
                if kind(d) != "-extra-key" {
                    return Err(format!(
                        "`{code}` needs `-extra-key` entries only; `{}` is not `-extra-key`",
                        d.text
                    ));
                }
                let (pre_id, src_sp) =
                    post_mapped_src(d).map_err(|e| format!("`{code}`: `{}` {e}", d.text))?;
                listed_pre.insert(pre_id);
                checked.push((d, src_sp));
            }
            for (d, src_sp) in checked {
                let has_sibling = sp
                    .space_candidates
                    .get(&src_sp)
                    .is_some_and(|cs| cs.iter().any(|c| !listed_pre.contains(c)));
                if has_sibling {
                    return Err(format!(
                        "`{code}` needs the whole moved space blocked; `{}` leaves uncolliding sibling candidates (`mock-other-observer`)",
                        d.text
                    ));
                }
            }
            Ok(())
        }
        "mock-other-observer" => {
            let mut listed_pre = std::collections::HashSet::new();
            let mut checked = Vec::with_capacity(diffs.len());
            for d in diffs {
                extra(d).map_err(|e| format!("`{code}`: `{}` {e}", d.text))?;
                let (pre_id, src_sp) =
                    post_mapped_src(d).map_err(|e| format!("`{code}`: `{}` {e}", d.text))?;
                listed_pre.insert(pre_id);
                checked.push((d, src_sp));
            }
            for (d, src_sp) in checked {
                let other_file = kind(d) == "-extra-local"
                    && d.text
                        .rsplit_once(" @ ")
                        .is_some_and(|(_, f)| !sp.pre_list_files.contains(f.as_bytes()));
                let has_sibling = sp
                    .space_candidates
                    .get(&src_sp)
                    .is_some_and(|cs| cs.iter().any(|c| !listed_pre.contains(c)));
                if !other_file && !has_sibling {
                    return Err(format!(
                        "`{code}` needs another observer's file or an uncolliding moved sibling; `{}` blocks its entire source space (`moved-listed-by-mistake`)",
                        d.text
                    ));
                }
            }
            Ok(())
        }
        "no-namespace-rule" => {
            if has_ns_rule {
                return Err(format!("`{code}` needs a table with no namespace rule"));
            }
            all("every entry a hand-only one", &hand_only)
        }
        "whole-namespace-empty" => {
            if !has_ns_rule {
                return Err(format!("`{code}` needs at least one namespace rule"));
            }
            all("every entry a namespace with no candidate", &|d| {
                if !matches!(kind(d).as_str(), "-extra-key" | "-space") {
                    return Err("is not an empty-namespace entry".to_owned());
                }
                match sp.pre_spaces.get(&d.key) {
                    Some(k) if k.kind == KeyKind::Namespace => Ok(()),
                    _ => Err("is not a namespace".to_owned()),
                }
            })
        }
        "whole-namespace-receives-moved" => {
            all("every entry a hand whole namespace whose mapped source space exists (W3)", &|d| {
                if kind(d) != "-whole" {
                    return Err("is not a hand whole entry".to_owned());
                }
                let receives = sp
                    .mapped(d.key)
                    .is_some_and(|(m, _)| m != d.key && sp.pre_spaces.contains_key(&m));
                if receives { Ok(()) } else { Err("receives no moved space".to_owned()) }
            })
        }
        "local-entry-wrong-file"
        | "file-entry-does-not-cover-external"
        | "key-entry-does-not-cover-local" => {
            let (gen_kind, hand_kind) = match code {
                "local-entry-wrong-file" => ("+local", "-extra-local"),
                "file-entry-does-not-cover-external" => ("+wide", "-extra-local"),
                _ => ("+local", "-extra-key"),
            };
            let gens: Vec<&CoverageDiff> = diffs.iter().filter(|d| kind(d) == gen_kind).collect();
            let hands: Vec<&CoverageDiff> = diffs.iter().filter(|d| kind(d) == hand_kind).collect();
            if gens.is_empty() || hands.is_empty() || gens.len() + hands.len() != diffs.len() {
                return Err(format!("`{code}` needs `{gen_kind}` and `{hand_kind}` entries only"));
            }
            for h in &hands {
                if !gens.iter().any(|g| g.key == h.key) {
                    return Err(format!(
                        "`{code}` needs `{}` to be the wrong form of a generated entry",
                        h.text
                    ));
                }
            }
            for g in &gens {
                if !hands.iter().any(|h| h.key == g.key) {
                    return Err(format!(
                        "`{code}` needs `{}` to have a matching wrong-form hand entry",
                        g.text
                    ));
                }
            }
            Ok(())
        }
        "deliberately-wrong" => {
            if sp.hand_empty {
                return Err(format!(
                    "`{code}` needs a non-empty hand `existing.txt` (empty hand list is `unlisted`)"
                ));
            }
            let mut has_gen = false;
            for d in diffs {
                let k = kind(d);
                if matches!(k.as_str(), "+wide" | "+local") {
                    has_gen = true;
                } else if k == "-whole"
                    && sp.pre_spaces.get(&d.key).is_some_and(|key| key.name == Name::Anonymous)
                {
                    // Hand listed an unnamed namespace directly instead of its local member.
                } else {
                    return Err(format!(
                        "`{code}` needs omitted generated candidate(s) (and/or direct unnamed `-whole`) from a non-empty hand list; `{}` does not match",
                        d.text
                    ));
                }
            }
            if !has_gen {
                return Err(format!("`{code}` needs at least one omitted generated candidate"));
            }
            Ok(())
        }
        other => Err(format!("no per-code check for `{other}`")),
    }
}

/// Ties a `differs` fixture to its code (round 2, S1): the code must be the
/// one [`ITEM9_FIXTURE_CODES`] gives the fixture, and it must pass its
/// per-code check.
fn item9_check_code(
    rel: &str,
    code: &str,
    diffs: &[CoverageDiff],
    sp: &Item9Spaces,
) -> Result<(), String> {
    match item9_table_code(rel) {
        Some(want) if want == code => {}
        Some(want) => {
            return Err(format!(
                "enumerate.txt says `differs: {code}`, but the fixture's code is `{want}`"
            ));
        }
        None => {
            return Err(format!(
                "enumerate.txt says `differs: {code}`, but the fixture is not in ITEM9_FIXTURE_CODES"
            ));
        }
    }
    item9_code_semantics(code, diffs, sp)
}

/// Coverage differences and spaces of one `rules/existing/` fixture, as
/// [`wp172_item9_enumerate_existing_fixtures`] computes them.
fn item9_fixture_coverage(dir: &Path) -> Result<(Vec<CoverageDiff>, Item9Spaces), String> {
    let own = match (readonly_of(dir)?, rebuilt_of(dir)?) {
        (None, None) => Own::All,
        (Some(ro), None) => Own::Listed(ro),
        (ro, Some(rb)) => Own::Rebuilt { readonly: ro.unwrap_or_default(), rebuilt: rb },
    };
    let lines = lines_of(dir)?;
    let (pre_recs, pre_lists) = common::with_side(dir, Side::A, |input| -> Result<_, String> {
        let empty = RuleTable::empty();
        let pre_recs = records(input, &empty, ReadOnly::EVERY_FILE, &[], &[], &[])?;
        let pre_out = with_own(input, &own, |ro| {
            slip_digest::digest(
                input,
                &Options {
                    rules: &empty,
                    read_only: ro,
                    existing: &[],
                    existing_local: &[],
                    existing_openings: &[],
                    detail: Detail::All,
                    names: false,
                    rule_use: false,
                    reach_net: false,
                    owned_lists: true,
                },
            )
        });
        Ok((pre_recs, pre_out.owned_lists))
    })??;
    common::with_side(dir, Side::B, |input| -> Result<_, String> {
        let plain = records(input, &RuleTable::empty(), ReadOnly::EVERY_FILE, &[], &[], &[])?;
        let t = table(&lines, &pre_recs, &plain)?;
        let (hand_ex, hand_loc) = existing_of(dir, &pre_recs, &plain)?;
        let gen_def = enumerate_pre_lists(&pre_lists, &t.table, false);
        let diffs = coverage_diffs(
            &pre_lists,
            &hand_ex,
            &hand_loc,
            &gen_def.existing,
            &gen_def.existing_local,
            &pre_recs,
            &plain,
        );
        let sp = Item9Spaces::new(
            &pre_lists,
            &pre_recs,
            &plain,
            &t.table,
            hand_ex.is_empty() && hand_loc.is_empty(),
        );
        Ok((diffs, sp))
    })?
}

/// WP-172 Stage 2 follow-ups round 3 (SF1): permanent code-matrix test.
/// Every `differs` fixture in [`ITEM9_FIXTURE_CODES`] must pass ONLY its own
/// code's semantic check and be rejected by EVERY other code in
/// [`ITEM9_ALLOWED_DIFFERS_CODES`] (strictly diagonal 33 x 14 matrix), and
/// every allowed code must be exercised by at least one fixture.
#[test]
fn wp172_item9_code_matrix_is_strictly_diagonal() {
    let dirs = common::dirs("rules");
    let mut covered_codes = BTreeSet::new();
    let mut violations = Vec::new();

    for (f, want) in ITEM9_FIXTURE_CODES {
        covered_codes.insert(*want);
        let d = dirs
            .iter()
            .find(|d| common::rel(d) == format!("rules/existing/{f}"))
            .unwrap_or_else(|| panic!("no fixture rules/existing/{f}"));
        let (diffs, sp) = item9_fixture_coverage(d).unwrap();
        if let Err(e) = item9_code_semantics(want, &diffs, &sp) {
            violations.push(format!("{f} [{want}]: own check failed: {e}"));
        }
        let also_pass: Vec<&str> = ITEM9_ALLOWED_DIFFERS_CODES
            .iter()
            .copied()
            .filter(|c| *c != *want)
            .filter(|c| item9_code_semantics(c, &diffs, &sp).is_ok())
            .collect();
        if !also_pass.is_empty() {
            violations.push(format!("{f} [{want}]: also passed wrong code(s) {also_pass:?}"));
        }
    }

    for &code in ITEM9_ALLOWED_DIFFERS_CODES {
        if !covered_codes.contains(code) {
            violations.push(format!("allowed code `{code}` has no fixture in ITEM9_FIXTURE_CODES"));
        }
    }

    assert!(
        violations.is_empty(),
        "item-9 code matrix is not strictly diagonal ({} violation(s)):\n{}",
        violations.len(),
        violations.join("\n")
    );
}

/// WP-172 Stage 2 follow-ups rounds 2 & 3 (S1 / SF1): a `differs` fixture is
/// tied to its code, and every semantic check rejects wrong shapes on its own
/// (killing M-R2-1, M-R2-2, SF1(a), SF1(b), Q2a, Q2b, Q2c, and empty-diff
/// vacuous truth).
#[allow(clippy::too_many_lines, reason = "exercises every item-9 semantic boundary")]
#[test]
fn wp172_item9_fixture_code_tie_rejects_wrong_codes() {
    let dir_of = |name: &str| {
        common::dirs("rules")
            .into_iter()
            .find(|d| common::rel(d) == format!("rules/existing/{name}"))
            .unwrap_or_else(|| panic!("no fixture rules/existing/{name}"))
    };

    // The table and the allow-list agree, and no fixture is listed twice.
    let mut seen = BTreeSet::new();
    for (f, c) in ITEM9_FIXTURE_CODES {
        assert!(ITEM9_ALLOWED_DIFFERS_CODES.contains(c), "{f}: `{c}` is not allowed");
        assert!(seen.insert(*f), "{f} is in ITEM9_FIXTURE_CODES twice");
    }
    assert!(ITEM9_ALLOWED_DIFFERS_CODES.contains(&"produced-space-member-stays"));

    // Vacuous-truth guard: every code rejects an empty diff slice.
    let (psms_diffs, psms_sp) = item9_fixture_coverage(&dir_of("chained-existing-left")).unwrap();
    for &code in ITEM9_ALLOWED_DIFFERS_CODES {
        let err = item9_code_semantics(code, &[], &psms_sp).unwrap_err();
        assert!(err.contains("at least one coverage difference"), "{code}: {err}");
    }

    // P1 (`chained-existing-left`): `acme` is moved (m(acme) = legacy) and
    // produced by `relocate acme => :: modern`; the staying `acme::y()` is
    // a produced space's member, not a member of an unmoved space.
    assert_eq!(psms_diffs.iter().map(|d| d.text.as_str()).collect::<Vec<_>>(), ["-wide acme::y()"]);
    item9_code_semantics("produced-space-member-stays", &psms_diffs, &psms_sp).unwrap();
    item9_check_code(
        "rules/existing/chained-existing-left",
        "produced-space-member-stays",
        &psms_diffs,
        &psms_sp,
    )
    .unwrap();
    let err = item9_code_semantics("hand-lists-unmoved-space", &psms_diffs, &psms_sp).unwrap_err();
    assert!(err.contains("m(n) != n"), "{err}");
    let err = item9_check_code(
        "rules/existing/chained-existing-left",
        "hand-lists-unmoved-space",
        &psms_diffs,
        &psms_sp,
    )
    .unwrap_err();
    assert!(err.contains("the fixture's code is `produced-space-member-stays`"), "{err}");

    // SF1(b) — `produced-space-member-stays` MUST reject a member that MOVED
    // (`acme::z()` moved to `modern::z()` in `chained-existing-left`, so it
    // does NOT stay at its pre-image key).
    let acme_sid = psms_diffs[0].space.unwrap();
    let y_key = psms_diffs[0].key;
    let z_key = *psms_sp
        .space_candidates
        .get(&acme_sid)
        .unwrap()
        .iter()
        .find(|&&k| k != y_key)
        .expect("chained-existing-left has moving candidate acme::z()");
    assert!(!psms_sp.member_stays(z_key), "acme::z() moved and must not count as staying");
    let moved_z_diff =
        CoverageDiff { text: "-wide acme::z()".to_owned(), key: z_key, space: Some(acme_sid) };
    let err =
        item9_code_semantics("produced-space-member-stays", &[moved_z_diff], &psms_sp).unwrap_err();
    assert!(err.contains("does not stay"), "{err}");

    // SF1(c) / Round 4 SF1 — kill Q2b: `produced-space-member-stays` MUST
    // reject disallowed diff kinds (`+wide`, `+local`, `-extra-key`, `-space`),
    // MUST reject `-extra-local` for a wide key (both standalone and paired
    // with a fake `-local`), and MUST reject `-whole acme` when any candidate
    // of `acme` moves (`acme::z()`).
    for (bad_text, want_err) in [
        ("+wide acme::y()", "hand-only member or staying whole-space entry"),
        ("+local acme::y()", "hand-only member or staying whole-space entry"),
        ("-extra-key acme::y()", "hand-only member or staying whole-space entry"),
        ("-space acme", "hand-only member or staying whole-space entry"),
        ("-extra-local acme::y() @ main.cpp", "without a paired `-local`"),
        ("-whole acme", "does not stay"),
    ] {
        let bad_key = if bad_text.ends_with(" acme") { acme_sid } else { y_key };
        let bad = CoverageDiff { text: bad_text.to_owned(), key: bad_key, space: Some(acme_sid) };
        let err =
            item9_code_semantics("produced-space-member-stays", &[bad], &psms_sp).unwrap_err();
        assert!(err.contains(want_err), "{bad_text}: {err}");
    }
    // Q2b strengthened: both a standalone `-local` for a wide key AND pairing
    // a wide key with a synthetic `-local` + `-extra-local` MUST be rejected
    // (wide key is not a local candidate).
    {
        let fake_local =
            CoverageDiff { text: "-local acme::y()".to_owned(), key: y_key, space: Some(acme_sid) };
        let err = item9_code_semantics(
            "produced-space-member-stays",
            std::slice::from_ref(&fake_local),
            &psms_sp,
        )
        .unwrap_err();
        assert!(err.contains("not a local candidate"), "{err}");
        let fake_pair = [
            fake_local,
            CoverageDiff {
                text: "-extra-local acme::y() @ main.cpp".to_owned(),
                key: y_key,
                space: Some(acme_sid),
            },
        ];
        let err =
            item9_code_semantics("produced-space-member-stays", &fake_pair, &psms_sp).unwrap_err();
        assert!(err.contains("not a local candidate"), "{err}");
    }

    // Round 4 SF1: all four relaxed `produced-space-member-stays` shapes
    // (`-local`+`-extra-local`, unnamed ns, mixed wide+local+unnamed, and
    // `-whole s` on a staying nested produced-scope space) pass their own
    // semantic check AND reject adversarial variants.
    {
        for shape in [
            "new-psms-local-simple",
            "new-psms-unnamed-ns",
            "new-psms-mixed",
            "new-psms-nested-whole",
        ] {
            let (s_diffs, s_sp) = item9_fixture_coverage(&dir_of(shape)).unwrap();
            item9_code_semantics("produced-space-member-stays", &s_diffs, &s_sp)
                .unwrap_or_else(|e| panic!("{shape}: {e}"));
        }

        // Adversarial variants on `new-psms-mixed` (has staying local `acme::s()`
        // in `acme` and staying local `acme::(anonymous namespace)::h()` in anon):
        let (mix_diffs, mix_sp) = item9_fixture_coverage(&dir_of("new-psms-mixed")).unwrap();
        let loc_s = mix_diffs.iter().find(|d| d.text == "-local acme::s()").unwrap().clone();
        let ext_s = mix_diffs
            .iter()
            .find(|d| d.text == "-extra-local acme::s() @ main.cpp")
            .unwrap()
            .clone();
        let loc_h = mix_diffs
            .iter()
            .find(|d| d.text == "-local acme::(anonymous namespace)::h()")
            .unwrap()
            .clone();
        let ext_h = mix_diffs
            .iter()
            .find(|d| d.text == "-extra-local acme::(anonymous namespace)::h() @ main.cpp")
            .unwrap()
            .clone();
        assert_ne!(loc_s.space, loc_h.space, "s and h live in different spaces");

        // 1. Standalone `-extra-local` for a real staying local key (no paired `-local`) -> rejected.
        let err = item9_code_semantics(
            "produced-space-member-stays",
            std::slice::from_ref(&ext_s),
            &mix_sp,
        )
        .unwrap_err();
        assert!(err.contains("without a paired `-local`"), "{err}");

        // 2. `-extra-local` whose space differs from its paired `-local` -> rejected.
        let wrong_space_ext = CoverageDiff { space: loc_h.space, ..ext_s.clone() };
        let err = item9_code_semantics(
            "produced-space-member-stays",
            &[loc_s.clone(), wrong_space_ext],
            &mix_sp,
        )
        .unwrap_err();
        assert!(err.contains("without a paired `-local`"), "{err}");

        // 3. `-extra-local` paired only with a DIFFERENT key's `-local` -> rejected.
        let err = item9_code_semantics(
            "produced-space-member-stays",
            &[loc_s.clone(), ext_h.clone()],
            &mix_sp,
        )
        .unwrap_err();
        assert!(err.contains("without a paired `-local`"), "{err}");

        // 4. `-extra-local` naming a wrong file even beside a valid `-local` -> rejected.
        let wrong_file_ext =
            CoverageDiff { text: "-extra-local acme::s() @ wrong.cpp".to_owned(), ..ext_s.clone() };
        let err = item9_code_semantics(
            "produced-space-member-stays",
            &[loc_s.clone(), wrong_file_ext],
            &mix_sp,
        )
        .unwrap_err();
        assert!(err.contains("file where the local candidate is not declared"), "{err}");

        // 5. `-whole` on an unnamed namespace in produced scope -> rejected.
        let anon_sid = loc_h.space.unwrap();
        let whole_anon = CoverageDiff {
            text: "-whole acme::(anonymous namespace)".to_owned(),
            key: anon_sid,
            space: Some(anon_sid),
        };
        let err = item9_code_semantics("produced-space-member-stays", &[whole_anon], &mix_sp)
            .unwrap_err();
        assert!(err.contains("named pre-image namespace"), "{err}");

        // 6. `-whole acme` on `new-psms-nested-whole` -> rejected because
        // `acme::z()` moved (even though `acme::sub` and `acme::sub::deep` stayed).
        let (nw_diffs, nw_sp) = item9_fixture_coverage(&dir_of("new-psms-nested-whole")).unwrap();
        assert!(nw_diffs.iter().any(|d| d.text == "-whole acme::sub"));
        let nw_acme = *nw_sp
            .pre_spaces
            .iter()
            .find(|(_, k)| matches!(&k.name, slip_model::keys::Name::Identifier(b) if b == b"acme"))
            .unwrap()
            .0;
        let whole_nw_acme =
            CoverageDiff { text: "-whole acme".to_owned(), key: nw_acme, space: Some(nw_acme) };
        let err = item9_code_semantics("produced-space-member-stays", &[whole_nw_acme], &nw_sp)
            .unwrap_err();
        assert!(err.contains("does not stay"), "{err}");
    }

    // Round 4 N1 — kill mutant `R1` (`member_stays` dropping `!post_moved_from`):
    // In `new-psms-moved-twin`, `legacy::z()` moved to `acme::z()` (so `acme::z()`
    // IS present in `post_keys`) while `acme::z()` moved to `modern::z()` (so
    // `acme::z()` IS ALSO in `post_moved_from`). `member_stays(acme::z())` MUST
    // return `false` ONLY because of `!post_moved_from`, rejecting both `-wide
    // acme::z()` and `-whole acme`.
    {
        let (twin_diffs, twin_sp) = item9_fixture_coverage(&dir_of("new-psms-moved-twin")).unwrap();
        assert_eq!(
            twin_diffs.iter().map(|d| d.text.as_str()).collect::<Vec<_>>(),
            ["-wide acme::y()"]
        );
        item9_code_semantics("produced-space-member-stays", &twin_diffs, &twin_sp).unwrap();
        let twin_acme = twin_diffs[0].space.unwrap();
        let twin_y = twin_diffs[0].key;
        let twin_z = *twin_sp
            .space_candidates
            .get(&twin_acme)
            .unwrap()
            .iter()
            .find(|&&k| k != twin_y)
            .expect("new-psms-moved-twin has moving candidate acme::z()");
        assert!(
            twin_sp.post_keys.contains(&twin_z),
            "post-image acme::z() (from legacy::z()) must occupy acme::z()'s key in post_keys"
        );
        assert!(
            twin_sp.post_moved_from.contains(&twin_z),
            "post-image modern::z() must map to acme::z() in post_moved_from"
        );
        assert!(
            !twin_sp.member_stays(twin_z),
            "acme::z() has a moved post-image twin and must NOT count as staying (kills R1)"
        );
        let twin_z_diff = CoverageDiff {
            text: "-wide acme::z()".to_owned(),
            key: twin_z,
            space: Some(twin_acme),
        };
        let err = item9_code_semantics("produced-space-member-stays", &[twin_z_diff], &twin_sp)
            .unwrap_err();
        assert!(err.contains("does not stay"), "{err}");
        let twin_whole_acme =
            CoverageDiff { text: "-whole acme".to_owned(), key: twin_acme, space: Some(twin_acme) };
        let err = item9_code_semantics("produced-space-member-stays", &[twin_whole_acme], &twin_sp)
            .unwrap_err();
        assert!(err.contains("does not stay"), "{err}");
    }

    // SF1(c) — kill Q2a: on a real fixture with a matched descendant beneath a
    // produced space (`produced-scope-reset-matched-descendant`: `acme` is
    // produced, `acme::sub` is matched by `legacy2 => acme::sub`, and
    // `acme::sub::deep` is beneath `acme::sub`), `Item9Spaces::produced_scope`
    // MUST reset to `false` at `acme::sub` (and stay `false` at `deep`), so
    // `produced-space-member-stays` MUST reject staying members of both spaces.
    {
        let (reset_diffs, reset_sp) =
            item9_fixture_coverage(&dir_of("produced-scope-reset-matched-descendant")).unwrap();
        assert!(reset_diffs.is_empty(), "reset fixture must be `same`: {reset_diffs:?}");
        let find_space = |name: &str| {
            *reset_sp
                .pre_spaces
                .iter()
                .find(|(_, k)| matches!(&k.name, slip_model::keys::Name::Identifier(b) if b == name.as_bytes()))
                .unwrap_or_else(|| panic!("missing space `{name}`"))
                .0
        };
        let reset_acme = find_space("acme");
        let sub_id = find_space("sub");
        let deep_id = find_space("deep");
        assert_eq!(reset_sp.produced_scope(reset_acme), Some(true));
        assert_eq!(reset_sp.moved(sub_id), Some(true));
        assert_eq!(reset_sp.produced_scope(sub_id), Some(false));
        assert_eq!(reset_sp.moved(deep_id), Some(true));
        assert_eq!(reset_sp.produced_scope(deep_id), Some(false));
        for (sid, label) in [(sub_id, "acme::sub::y()"), (deep_id, "acme::sub::deep::d()")] {
            let member_key = reset_sp.space_candidates[&sid][0];
            assert!(reset_sp.member_stays(member_key), "{label} stays in post-image");
            let syn =
                CoverageDiff { text: format!("-wide {label}"), key: member_key, space: Some(sid) };
            let err =
                item9_code_semantics("produced-space-member-stays", &[syn], &reset_sp).unwrap_err();
            assert!(err.contains("no rule produces"), "{label}: {err}");
        }
        // `-whole` on a reset descendant (outside produced scope) MUST also be rejected.
        for (sid, label) in [(sub_id, "acme::sub"), (deep_id, "acme::sub::deep")] {
            let syn_whole =
                CoverageDiff { text: format!("-whole {label}"), key: sid, space: Some(sid) };
            let err = item9_code_semantics("produced-space-member-stays", &[syn_whole], &reset_sp)
                .unwrap_err();
            assert!(err.contains("no rule produces"), "{label}: {err}");
        }
    }

    // Same Q2a reset check on expanding-move fixture
    // `out-of-line-existing-class-lexical-change` (`relocate outer => outer::inner`).
    {
        let (_, exp_sp) =
            item9_fixture_coverage(&dir_of("out-of-line-existing-class-lexical-change")).unwrap();
        let inner_id = *exp_sp
            .pre_spaces
            .iter()
            .find(
                |(_, k)| matches!(&k.name, slip_model::keys::Name::Identifier(b) if b == b"inner"),
            )
            .unwrap()
            .0;
        assert_eq!(exp_sp.moved(inner_id), Some(true));
        assert_eq!(exp_sp.produced_scope(inner_id), Some(false));
        let inner_member = exp_sp.space_candidates[&inner_id][0];
        assert!(exp_sp.member_stays(inner_member));
        let syn = CoverageDiff {
            text: "-wide outer::inner::h()".to_owned(),
            key: inner_member,
            space: Some(inner_id),
        };
        let err = item9_code_semantics("produced-space-member-stays", &[syn], &exp_sp).unwrap_err();
        assert!(err.contains("no rule produces"), "{err}");
    }

    // `r2-part-on-staying-namespace`: `acme` is produced but no rule moves it:
    // `produced-space-member-stays` is refused by its own check.
    let (diffs, sp) = item9_fixture_coverage(&dir_of("r2-part-on-staying-namespace")).unwrap();
    item9_code_semantics("hand-lists-unmoved-space", &diffs, &sp).unwrap();
    let err = item9_code_semantics("produced-space-member-stays", &diffs, &sp).unwrap_err();
    assert!(err.contains("m(n) = n"), "{err}");

    // Table-tie guard (kills M-R2-1): even when a `(diffs, sp)` satisfies a
    // code's semantic check, `item9_check_code` refuses both a fixture outside
    // `ITEM9_FIXTURE_CODES` and a fixture mapped to a different code in the table.
    let (dummy_diffs, dummy_sp) =
        item9_fixture_coverage(&dir_of("probe-abort-stays-only")).unwrap();
    item9_code_semantics("dummy-entry", &dummy_diffs, &dummy_sp).unwrap();
    item9_check_code(
        "rules/existing/probe-abort-stays-only",
        "dummy-entry",
        &dummy_diffs,
        &dummy_sp,
    )
    .unwrap();
    let err =
        item9_code_semantics("hand-lists-unmoved-space", &dummy_diffs, &dummy_sp).unwrap_err();
    assert!(err.contains("dummy-entry"), "{err}");
    let err = item9_check_code(
        "rules/existing/chained-existing-left",
        "dummy-entry",
        &dummy_diffs,
        &dummy_sp,
    )
    .unwrap_err();
    assert!(err.contains("the fixture's code is `produced-space-member-stays`"), "{err}");
    let err =
        item9_check_code("rules/existing/no-such-fixture", "dummy-entry", &dummy_diffs, &dummy_sp)
            .unwrap_err();
    assert!(err.contains("not in ITEM9_FIXTURE_CODES"), "{err}");

    // SF1(a): wrong-form codes MUST require a hand entry (`!hands.is_empty()`),
    // rejecting `unlisted` and partial-omission fixtures.
    let (unlisted_diffs, unlisted_sp) = item9_fixture_coverage(&dir_of("unlisted")).unwrap();
    item9_code_semantics("unlisted", &unlisted_diffs, &unlisted_sp).unwrap();
    for wrong_form in [
        "file-entry-does-not-cover-external",
        "local-entry-wrong-file",
        "key-entry-does-not-cover-local",
    ] {
        item9_code_semantics(wrong_form, &unlisted_diffs, &unlisted_sp).unwrap_err();
    }

    // PR #70 Fix Round 1 — WA1 (W3 on `-whole`), SF1 (R5), SF2 (R6), and
    // adversarial variants of "validator relaxed beyond its documented claim".
    let find_space_path = |sp: &Item9Spaces, segs: &[&str]| -> slip_model::Digest {
        use slip_model::keys::{Name, Parent};
        let mut parent = Parent::Root;
        let mut cur = None;
        for &seg in segs {
            let found = sp
                .pre_spaces
                .iter()
                .find(|(_, k)| {
                    k.parent == parent
                        && matches!(&k.name, Name::Identifier(b) if b == seg.as_bytes())
                })
                .unwrap_or_else(|| panic!("missing pre-image space segment `{seg}` in {segs:?}"))
                .0;
            cur = Some(*found);
            parent = Parent::Unit(*found);
        }
        cur.expect("non-empty path")
    };

    // WA1: `-whole` MUST be rejected at depth 0 (`acme`), depth 1 (`acme::sub`),
    // and depth 2 (`acme::mid`) whenever `s` or a descendant receives a moved
    // space (W3), while each fixture's valid member-wise list passes.
    for (fx, segs, label, want_err) in [
        ("psms-whole-acme-receives", &["acme"][..], "acme", "receives a moved space (W3)"),
        (
            "psms-whole-sub-receives-moved",
            &["acme", "sub"][..],
            "acme::sub",
            "receives a moved space (W3)",
        ),
        (
            "psms-whole-desc-receives",
            &["acme", "mid"][..],
            "acme::mid",
            "receives a moved space (W3)",
        ),
        // WA1-V8: 3-step chain (`old => mid_ns => acme => modern`) receiving `mid_ns::sub`.
        (
            "psms-whole-chained-receives",
            &["acme", "sub"][..],
            "acme::sub",
            "receives a moved space (W3)",
        ),
    ] {
        let (fx_diffs, fx_sp) = item9_fixture_coverage(&dir_of(fx)).unwrap();
        item9_code_semantics("produced-space-member-stays", &fx_diffs, &fx_sp)
            .unwrap_or_else(|e| panic!("{fx} valid hand list: {e}"));
        let sid = find_space_path(&fx_sp, segs);
        let syn_whole =
            CoverageDiff { text: format!("-whole {label}"), key: sid, space: Some(sid) };
        let err =
            item9_code_semantics("produced-space-member-stays", &[syn_whole], &fx_sp).unwrap_err();
        assert!(err.contains(want_err), "{fx} -whole {label}: {err}");
    }

    // WA1 strict-descendant W3 (kills `WA1-M2` via Err -> Ok flip): `s` itself
    // receives NO moved space (`!space_receives_moved(s)`), while a strict
    // descendant (empty in pre-image, depth-3 post-image-only, or flattened
    // target) receives a moved space -> `-whole s` MUST be rejected.
    for (fx, segs, label) in [
        ("psms-whole-strict-desc-receives", &["acme", "mid"][..], "acme::mid"),
        ("psms-whole-deep-post-desc-receives", &["acme", "mid"][..], "acme::mid"),
        ("psms-whole-deep-post-desc-receives", &["acme", "mid", "sub"][..], "acme::mid::sub"),
        ("psms-whole-flatten-into-desc", &["acme", "mid"][..], "acme::mid"),
    ] {
        let (fx_diffs, fx_sp) = item9_fixture_coverage(&dir_of(fx)).unwrap();
        item9_code_semantics("produced-space-member-stays", &fx_diffs, &fx_sp)
            .unwrap_or_else(|e| panic!("{fx} valid hand list: {e}"));
        let sid = find_space_path(&fx_sp, segs);
        assert!(
            !fx_sp.space_receives_moved(sid),
            "{fx}: {label} itself must NOT receive a moved space so WA1-M2 is cleanly exercised"
        );
        let syn_whole =
            CoverageDiff { text: format!("-whole {label}"), key: sid, space: Some(sid) };
        let err =
            item9_code_semantics("produced-space-member-stays", &[syn_whole], &fx_sp).unwrap_err();
        assert!(
            err.contains("encloses a descendant space that receives a moved space (W3)"),
            "{fx} -whole {label}: {err}"
        );
    }

    // WA1 positive control: sibling receives moved space (`acme::sib` receives
    // `legacy::sib`) while `acme::sub`'s subtree receives nothing -> `-whole acme::sub`
    // MUST still be accepted.
    {
        let (sib_diffs, sib_sp) =
            item9_fixture_coverage(&dir_of("psms-whole-sibling-receives")).unwrap();
        assert!(
            sib_diffs.iter().any(|d| d.text == "-whole acme::sub"),
            "psms-whole-sibling-receives must emit -whole acme::sub: {sib_diffs:?}"
        );
        item9_code_semantics("produced-space-member-stays", &sib_diffs, &sib_sp).unwrap();
    }

    // WA1-V9: single-entity arrival into `s` (`relocate other::q() => acme::sub :: q`)
    // without any moved space -> `-whole acme::sub` MUST be rejected (W4).
    {
        let (ent_diffs, ent_sp) =
            item9_fixture_coverage(&dir_of("psms-whole-entity-into-sub")).unwrap();
        item9_code_semantics("produced-space-member-stays", &ent_diffs, &ent_sp).unwrap();
        let sub_id = find_space_path(&ent_sp, &["acme", "sub"]);
        assert!(!ent_sp.space_receives_moved(sub_id));
        let syn_whole =
            CoverageDiff { text: "-whole acme::sub".to_owned(), key: sub_id, space: Some(sub_id) };
        let err =
            item9_code_semantics("produced-space-member-stays", &[syn_whole], &ent_sp).unwrap_err();
        assert!(err.contains("receives a moved entity into its subtree (W4)"), "{err}");
    }

    // SF1 (kills `R5`): reset descendant *below* a whole-listed `s` (`acme::mid`
    // in produced scope, `acme::mid::sub` reset by `relocate legacy2 => acme::mid :: sub`).
    // Tested both on the real fixture AND on a null-move observer clone (with
    // `legacy2` absent from `pre_spaces` so W3 does NOT fire), ensuring turning
    // off the subtree produced-scope check flips Err -> Ok(()).
    {
        let (rd_diffs, rd_sp) = item9_fixture_coverage(&dir_of("psms-whole-reset-desc")).unwrap();
        item9_code_semantics("produced-space-member-stays", &rd_diffs, &rd_sp).unwrap();
        let mid_id = find_space_path(&rd_sp, &["acme", "mid"]);
        let sub_id = find_space_path(&rd_sp, &["acme", "mid", "sub"]);
        let legacy2_id = find_space_path(&rd_sp, &["legacy2"]);
        assert_eq!(rd_sp.produced_scope(mid_id), Some(true));
        assert_eq!(rd_sp.produced_scope(sub_id), Some(false));
        let syn_whole =
            CoverageDiff { text: "-whole acme::mid".to_owned(), key: mid_id, space: Some(mid_id) };
        let err = item9_code_semantics(
            "produced-space-member-stays",
            std::slice::from_ref(&syn_whole),
            &rd_sp,
        )
        .unwrap_err();
        assert!(err.contains("outside the produced space's scope"), "{err}");

        // Null-move observer clone: `legacy2` is absent from `pre_spaces`, so
        // W3 is false on both `acme::mid` and `acme::mid::sub`; ONLY R5's
        // subtree produced-scope check rejects `-whole acme::mid`.
        let mut no_src_sp = rd_sp.clone();
        no_src_sp.pre_spaces.remove(&legacy2_id);
        assert!(!no_src_sp.space_receives_moved(mid_id));
        assert!(!no_src_sp.space_receives_moved(sub_id));
        let err = item9_code_semantics("produced-space-member-stays", &[syn_whole], &no_src_sp)
            .unwrap_err();
        assert!(err.contains("outside the produced space's scope"), "{err}");
    }

    // SF2 (kills `R6`): synthetic `-whole` on an empty, named, moved space in
    // produced scope (`acme::sub {}` in `psms-whole-empty-sub`) MUST be
    // rejected by the `cands.is_empty()` guard.
    {
        let (emp_diffs, emp_sp) = item9_fixture_coverage(&dir_of("psms-whole-empty-sub")).unwrap();
        item9_code_semantics("whole-namespace-empty", &emp_diffs, &emp_sp).unwrap();
        let sub_id = find_space_path(&emp_sp, &["acme", "sub"]);
        assert_eq!(emp_sp.moved(sub_id), Some(true));
        assert_eq!(emp_sp.produced_scope(sub_id), Some(true));
        assert!(emp_sp.subtree_candidates(sub_id).is_empty());
        assert!(!emp_sp.space_receives_moved(sub_id));
        let syn_whole =
            CoverageDiff { text: "-whole acme::sub".to_owned(), key: sub_id, space: Some(sub_id) };
        let err =
            item9_code_semantics("produced-space-member-stays", &[syn_whole], &emp_sp).unwrap_err();
        assert!(err.contains("no pre-image candidates"), "{err}");
    }
}

/// Kiln WP-3728 (`skipped_inclusions`) & WP-3729 (`PpRecordScope::Full`)
/// variant probes for WP-180 narrowing:
/// 1. Nested skipped `#include` inside an inner `#if 0` propagates `has_skipped_inc`
///    up `enclosing` to the outer owned-macro `#ifndef OWN_M` -> refused (WA1).
/// 2. Skipped `#import` and `#embed` inside an owned-macro `#ifndef OWN_M` -> refused (WA1).
/// 3. Read-only header with macro/decl-only skipped group (no inclusion) -> determinate.
/// 4. Non-read-only file on a read-only chain with decl-only skipped group (no inclusion)
///    -> STILL refused (owned decls can hide directly in the skipped group).
/// 5. `PpRecordScope::Structure` (not `Full`) fails closed as incomplete inclusions.
#[test]
fn wp180_wp3728_and_wp3729_narrowing_probes() {
    let wa1 = Some(Cause::Unsupported("ownership/skipped-group-reads-owned-macro"));
    let cause = |o: &Output, ok| o.causes.iter().find(|(k, _)| *k == ok).map(|(_, c)| *c);

    // 1. Nested skipped `#include` inside inner `#if 0` inside outer `#ifndef OWN_M`:
    let (out, ok) = wp180_snippet_digest(
        &[
            ("extra.h", "\n"),
            (
                "dep.h",
                "#ifndef OWN_M\n#if 0\n#include \"extra.h\"\n#endif\n#endif\nnamespace dep_ns { int ok(); }\n",
            ),
            (
                "main.cpp",
                "#define OWN_M 1\n#include \"dep.h\"\nnamespace acme { struct Ok { int v; }; }\nint u(acme::Ok* p) { return p->v; }\n",
            ),
        ],
        &["dep.h"],
    );
    assert_eq!(cause(&out, ok), wa1, "nested skipped #include must propagate to outer cond");
    assert_eq!(out.skipped_group_opener, Some((b"/case/dep.h".to_vec(), 1, 1)));

    // 2. Skipped `#import` and `#embed` in read-only dep.h:
    for (label, dir) in
        [("skipped-import", "#import \"extra.h\""), ("skipped-embed", "#embed \"extra.h\"")]
    {
        let dep = format!("#ifndef OWN_M\n{dir}\n#endif\nnamespace dep_ns {{ int ok(); }}\n");
        let (out, ok) = wp180_snippet_digest(
            &[
                ("extra.h", "\n"),
                ("dep.h", &dep),
                (
                    "main.cpp",
                    "#define OWN_M 1\n#include \"dep.h\"\nnamespace acme { struct Ok { int v; }; }\nint u(acme::Ok* p) { return p->v; }\n",
                ),
            ],
            &["dep.h"],
        );
        assert_eq!(cause(&out, ok), wa1, "{label} must refuse");
    }

    // 3. Read-only header with macro/decl-only skipped group (no inclusion) -> determinate:
    let (out, ok) = wp180_snippet_digest(
        &[
            (
                "dep.h",
                "#ifndef OWN_M\n#define DEP_OPT 1\nnamespace dep_ns { int extra(); }\n#endif\nnamespace dep_ns { int ok(); }\n",
            ),
            (
                "main.cpp",
                "#define OWN_M 1\n#include \"dep.h\"\nnamespace acme { struct Ok { int v; }; }\nint u(acme::Ok* p) { return p->v; }\n",
            ),
        ],
        &["dep.h"],
    );
    assert_eq!(cause(&out, ok), None, "RO decl/macro-only skipped group must be determinate");
    assert!(out.made.iter().any(|m| m.name == "acme::Ok"));

    // 4. Non-read-only file on RO chain with decl-only skipped group -> STILL refused:
    let (out, ok) = wp180_snippet_digest(
        &[
            (
                "own.h",
                "#ifndef OWN_M\nnamespace acme { struct Hidden { int v; }; }\n#endif\nnamespace own_ns { int ok(); }\n",
            ),
            ("dep.h", "#include \"own.h\"\n"),
            (
                "main.cpp",
                "#define OWN_M 1\n#include \"dep.h\"\nnamespace acme { struct Ok { int v; }; }\nint u(acme::Ok* p) { return p->v; }\n",
            ),
        ],
        &["dep.h"],
    );
    assert_eq!(cause(&out, ok), wa1, "non-RO file on RO chain without #include must still refuse");
}

// ---- Design 180r P1: rule (d′) over Kiln's `push_of`, `__COUNTER__`, interims (A)/(B) ----
//
// Every case below carries its clang 19 proof: `here` is `clang++-19 -std=c++20 -E -P` of the
// observer's `main.cpp` (owned headers included), `dep` is the dependency's own build of
// `dep/dep.h` alone, with every owned file other than `own/own.h` absent and its flags standing
// for the owned macros' values there; the number is how many `dep_f` survive. A refusal is
// justified where the two differ (the group skipped here is taken there); `same` marks a case
// where they agree. Generator: `.build/impl-180r-p1/proof.py` (review h's for `h*`).

const R180_OWN: &str = "#pragma once\nnamespace acme { struct T { int v; }; }\n";
const R180_MAIN: &str =
    "#include \"own/own.h\"\n#include \"dep/dep.h\"\nint u(acme::T* p) { return p->v; }\n";
const R180_HOOKS_MAIN: &str = "#include \"own/hooks.h\"\n#include \"own/own.h\"\n#include \"dep/dep.h\"\nint u(acme::T* p) { return p->v; }\n";
/// The tail of every `dep.h`: the group the head's last line opens hides an
/// inclusion of the owned header and a declaration that uses it.
const R180_TAIL: &str =
    "#include \"../own/own.h\"\nint dep_f(acme::T*);\n#endif\nnamespace dep_ns { void k(); }\n";

fn r180_push(n: &str) -> String {
    format!("#pragma push_macro(\"{n}\")\n")
}

fn r180_pop(n: &str) -> String {
    format!("#pragma pop_macro(\"{n}\")\n")
}

/// The outcome of one case: whether `<order>` was refused by rule (2), and
/// the counted sites `(file tail, line, count, macros)`.
struct R180 {
    scratch: scratch::Scratch,
    refused: bool,
    sites: Vec<(String, u64, u64, Vec<String>)>,
    /// The refusal's opener `(file tail, line)`, when one was recorded.
    opener: Option<(String, u64)>,
    /// `Output::cmdline_once_guard_skips` (WP-247 fix round 1).
    cmdline_skips: u64,
}

/// Digests `main` (default [`R180_MAIN`]) with `dep/dep.h = head + R180_TAIL`
/// and the extra owned files, under `argv`.
fn r180_case(
    name: &str,
    head: &str,
    extra: &[(&str, &str)],
    main: Option<&str>,
    argv: &[&[u8]],
) -> R180 {
    r180_whole(name, &format!("{head}{R180_TAIL}"), extra, main, argv)
}

/// As [`r180_case`], with `dep/dep.h` given whole (no tail).
fn r180_whole(
    name: &str,
    dep: &str,
    extra: &[(&str, &str)],
    main: Option<&str>,
    argv: &[&[u8]],
) -> R180 {
    r180_linked(name, dep, extra, main, argv, &[])
}

fn r180_scratch(name: &str, files: &[(&str, &str)]) -> scratch::Scratch {
    let scratch =
        scratch::Scratch::from_root(common::work_root, &format!("wp180r-{name}")).unwrap();
    wp180_write_case(scratch.path(), files);
    scratch
}

#[test]
fn wp180_review_fixtures_keep_reused_case_labels_separate() {
    let make = || r180_linked("c2", "#pragma once\n", &[], None, &[], &[]);
    let first = make();
    let second = make();
    let first_path = first.scratch.path().to_owned();
    let second_path = second.scratch.path().to_owned();
    assert_ne!(first_path, second_path);
    drop((first, second));
    assert!(!first_path.exists());
    assert!(!second_path.exists());
}

#[test]
fn scratch_retains_a_panicking_case_and_cleans_up_a_passing_case() {
    let mut kept = None;
    let fail = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let scratch = scratch::Scratch::from_root(common::work_root, "scratch-panic").unwrap();
        let evidence = scratch.join("evidence.txt");
        std::fs::write(&evidence, "fixture evidence").unwrap();
        kept = Some(evidence);
        panic!("fixture failed");
    }));
    assert!(fail.is_err());
    let evidence = kept.unwrap();
    assert_eq!(std::fs::read_to_string(&evidence).unwrap(), "fixture evidence");
    std::fs::remove_dir_all(evidence.parent().unwrap()).unwrap();

    let scratch = scratch::Scratch::from_root(common::work_root, "scratch-pass").unwrap();
    let path = scratch.to_path_buf();
    drop(scratch);
    assert!(!path.exists());
}

/// As [`r180_whole`], with symlinks `(path, target)` made after the files.
fn r180_linked(
    name: &str,
    dep: &str,
    extra: &[(&str, &str)],
    main: Option<&str>,
    argv: &[&[u8]],
    links: &[(&str, &str)],
) -> R180 {
    let mut files: Vec<(&str, &str)> =
        vec![("own/own.h", R180_OWN), ("dep/dep.h", dep), ("main.cpp", main.unwrap_or(R180_MAIN))];
    files.extend_from_slice(extra);
    let scratch = r180_scratch(name, &files);
    let root = scratch.path();
    for (path, target) in links {
        std::os::unix::fs::symlink(target, root.join(path)).unwrap();
    }
    let (out, ok) = wp180_disk_digest(root, "main.cpp", argv, |_| {});
    let wa1 = Cause::Unsupported("ownership/skipped-group-reads-owned-macro");
    let refused = out.causes.iter().any(|(k, c)| *k == ok && *c == wa1);
    let sites = out
        .cmdline_skipped_groups
        .iter()
        .map(|g| {
            let f = String::from_utf8_lossy(&g.file);
            let tail = f.rsplit('/').next().unwrap_or(&f).to_owned();
            (tail, g.line, g.count, g.macros.clone())
        })
        .collect();
    let opener = out.skipped_group_opener.as_ref().map(|(f, line, _)| {
        let f = String::from_utf8_lossy(f);
        (f.rsplit('/').next().unwrap_or(&f).to_owned(), *line)
    });
    R180 { scratch, refused, sites, opener, cmdline_skips: out.cmdline_once_guard_skips }
}

/// The line of a head's last line (the conditional whose group the tail closes).
fn r180_line(head: &str) -> u64 {
    head.lines().count() as u64
}

fn r180_site(head: &str, macros: &[&str]) -> Vec<(String, u64, u64, Vec<String>)> {
    vec![("dep.h".to_owned(), r180_line(head), 1, macros.iter().map(|&m| m.to_owned()).collect())]
}

/// Re-check h, WA-h1 (rule (2) on main): an owned or owned-chosen push/pop
/// of `M` inside a read-only push…pop of `M` makes the read-only pops match
/// other pushes than in the dependency's build. Rule (d′) 3: the owned event
/// forms a cross-class pair with a clean pop, which sets `L(M)`, so the
/// enclosing clean pair is unfaithful too (mutants M1, M6, M7, M10).
#[test]
fn wp180_rule2_ro_pop_after_owned_stack_shift_refused() {
    let (p, q) = (r180_push("M"), r180_pop("M"));
    // h06: an owned push between. clang: here 0, dep (no owned push) 1.
    let h06 = format!("#define M 1\n{p}#define M 0\n{p}#include \"../own/shift.h\"\n{q}{q}#if M\n");
    let r = r180_case("h06", &h06, &[("own/shift.h", &p)], None, &[]);
    assert!(r.refused && r.sites.is_empty(), "h06: {:?}", r.sites);
    // h06b: an owned pop between. clang: here 0, dep 1.
    let h06b = format!("#define M 0\n{p}#define M 1\n{p}#include \"../own/shift.h\"\n{q}#if M\n");
    let r = r180_case("h06b", &h06b, &[("own/shift.h", &q)], None, &[]);
    assert!(r.refused && r.sites.is_empty(), "h06b: {:?}", r.sites);
    // h06c: the owned push under an owned `#ifdef A`, built with -DA. clang:
    // here 0, dep (-DA, no owned push) 1. Refused, and not counted.
    let shift_c = format!("#ifdef A\n{p}#endif\n");
    let r = r180_case("h06c", &h06, &[("own/shift.h", &shift_c)], None, &[b"-DA"]);
    assert!(r.refused, "h06c: refused");
    assert!(r.sites.is_empty(), "h06c: a refused group is never counted: {:?}", r.sites);
    // h06d: an owned macro expands to `_Pragma("push_macro")` in read-only
    // code: interim (A) makes the push influenced. clang: here 0, dep
    // (OWN_PROLOGUE empty) 1.
    let prologue = format!("#define M 1\n{p}#define M 0\n{p}OWN_PROLOGUE\n{q}{q}#if M\n");
    let hooks = "#define OWN_PROLOGUE _Pragma(\"push_macro(\\\"M\\\")\")\n";
    let r = r180_case("h06d", &prologue, &[("own/hooks.h", hooks)], Some(R180_HOOKS_MAIN), &[]);
    assert!(r.refused, "h06d: {:?}", r.sites);
}

/// Design 180r §0.5: "owned file" and "influenced" are not one side. An
/// influenced/influenced pair (`r01`, and variant V1 `r01b` with nothing
/// between), an owned/influenced pair either way round (V15 `o3`, V16 `o4`)
/// and an owned bracket around a non-owned directive (`r04b`, and variant
/// V11 `o1` with a clean `#define`) are unfaithful; a read-only
/// bracket chosen by an owned macro (`r04a`) too. An owned bracket of owned
/// directives only, alone (`o2`, variant V12) or nested in a clean pair
/// (`r03`), was not refused (mutants M2, M3); design 180r3 G1 refuses every
/// judged read of an evented name, so both are named over-refusals until P3.
#[test]
fn wp180r_rule2_influenced_pair_and_mixed_bracket_refused() {
    let (p, q) = (r180_push("M"), r180_pop("M"));
    let main = Some(R180_HOOKS_MAIN);
    // r01. clang: here 0, dep (-DOWN_X=1 -DOWN_Y=1) 1.
    let r01 = format!(
        "#define M 1\n#if OWN_X\n{p}#undef M\n#define M 0\n#endif\n#if OWN_Y == 2\n{q}#endif\n#if !M\n"
    );
    let hooks = "#define OWN_X 1\n#define OWN_Y 2\n";
    let r = r180_case("r01", &r01, &[("own/hooks.h", hooks)], main, &[]);
    assert!(r.refused, "r01");
    // r01b (V1). clang: here 0, dep (-DOWN_X=0 -DOWN_Y=1) 1.
    let r01b =
        format!("#define M 1\n{p}#define M 0\n#if OWN_X\n{p}#endif\n#if OWN_Y\n{q}#endif\n#if M\n");
    let hooks = "#define OWN_X 1\n#define OWN_Y 1\n";
    let r = r180_case("r01b", &r01b, &[("own/hooks.h", hooks)], main, &[]);
    assert!(r.refused, "r01b");
    // r04a. clang: here 0, dep (-DOWN_X=1) 1.
    let ro_bracket = format!(
        "#define M 1\n#ifdef OWNED_HDR\n{p}#endif\n#if OWN_X\n#undef M\n#define M 0\n#endif\n\
         #ifdef OWNED_HDR\n{q}#endif\n#if !M\n"
    );
    let hooks = "#define OWNED_HDR\n#define OWN_X 1\n";
    let r = r180_case("r04a", &ro_bracket, &[("own/hooks.h", hooks)], main, &[]);
    assert!(r.refused, "r04a");
    // r04b. clang: here 0, dep (-DOWN_X=1) 1.
    let r04b = "#define M 1\n#include \"../own/push.h\"\n#if OWN_X\n#undef M\n#define M 0\n#endif\n\
                #include \"../own/pop.h\"\n#if !M\n";
    let extra = [("own/hooks.h", "#define OWN_X 1\n"), ("own/push.h", &p), ("own/pop.h", &q)];
    let r = r180_case("r04b", r04b, &extra, main, &[]);
    assert!(r.refused, "r04b (M3)");
    // o1 (V11). clang: here 0, dep 1.
    let o1 =
        "#define M 1\n#include \"../own/push.h\"\n#define M 0\n#include \"../own/pop.h\"\n#if !M\n";
    let r = r180_case("o1", o1, &[("own/push.h", &p), ("own/pop.h", &q)], None, &[]);
    assert!(r.refused, "o1");
    // o3 (V15): an owned push popped by an influenced pop, inside a clean
    // push. clang: here 0, dep (-DOWN_Y=1) 1.
    let o3 = format!(
        "#define M 1\n{p}#define M 2\n#include \"../own/push.h\"\n#if OWN_Y\n{q}#endif\n#if M == 1\n"
    );
    let extra = [("own/hooks.h", "#define OWN_Y 1\n"), ("own/push.h", &p)];
    let r = r180_case("o3", &o3, &extra, main, &[]);
    assert!(r.refused, "o3 (M2)");
    // o4 (V16): an influenced push popped by an owned pop, inside a clean
    // push. clang: here 0, dep (-DOWN_Y=1) 1.
    let o4 = format!(
        "#define M 1\n{p}#define M 2\n#if OWN_Y\n{p}#endif\n#define M 3\n#include \"../own/pop.h\"\n\
         #if M != 2\n"
    );
    let extra = [("own/hooks.h", "#define OWN_Y 1\n"), ("own/pop.h", &q)];
    let r = r180_case("o4", &o4, &extra, main, &[]);
    assert!(r.refused, "o4");
    // o2 (V12). clang: here 0, dep 0 (same). Design 180r3 §2.4: `M` is evented, so the judged
    // read is refused by rule (2) (d), an over-refusal. P3: not refused.
    let bracket = format!("{p}#undef M\n#define M 0\n{q}");
    let o2 = "#define M 1\n#include \"../own/bracket.h\"\n#if !M\n";
    let r = r180_case("o2", o2, &[("own/bracket.h", &bracket)], None, &[]);
    assert!(r.refused, "o2: an owned bracket (design 180r3 over-refusal)");
    // r03. clang: here 0, dep 0 (same). Design 180r3 §2.4: refused as `o2`. P3: not refused.
    let bracket = format!("{p}#undef M\n{q}");
    let r03 = format!("#define M 1\n{p}#define M 0\n#include \"../own/bracket.h\"\n{q}#if !M\n");
    let r = r180_case("r03", &r03, &[("own/bracket.h", &bracket)], None, &[]);
    assert!(r.refused, "r03: design 180r3 over-refusal");
}

/// Design 180r §0.6: a `__COUNTER__` expansion that is owned (`r02o`; an
/// owned conditional's, V7 `c4`), influenced (`r02`), or produced by an owned
/// macro (V4 `c1`) or one defined under an influenced group (V5 `c2`) changes
/// a later read-only `#if __COUNTER__` (mutant M9). Design 180r3 G2 refuses
/// every judged `__COUNTER__` read, so `c3` (a `-D` macro) and `c0` (a
/// read-only expansion) are refused too: named over-refusals until P3.
#[test]
fn wp180r_rule2_counter_after_owned_expansion_refused() {
    let main = Some(R180_HOOKS_MAIN);
    let read = "#if __COUNTER__ == 0\n";
    // r02. clang: here 0, dep 1.
    let r02 = format!("#ifdef OWNED_HDR\nenum {{ own_e = __COUNTER__ }};\n#endif\n{read}");
    let r = r180_case("r02", &r02, &[("own/hooks.h", "#define OWNED_HDR\n")], main, &[]);
    assert!(r.refused, "r02 (M9)");
    // r02o. clang: here 0, dep 1.
    let hooks = "enum { own_e = __COUNTER__ };\n";
    let r = r180_case("r02o", read, &[("own/hooks.h", hooks)], main, &[]);
    assert!(r.refused, "r02o");
    // c4 (V7). clang: here 0, dep 1.
    let main_c4 = "#include \"own/own.h\"\n#if __COUNTER__ >= 0\n#endif\n#include \"dep/dep.h\"\n\
                   int u(acme::T* p) { return p->v; }\n";
    let r = r180_case("c4", read, &[], Some(main_c4), &[]);
    assert!(r.refused, "c4");
    // c1 (V4). clang: here 0, dep (-DOWN_ID=0) 1.
    let c1 = format!("enum {{ e = OWN_ID }};\n{read}");
    let r = r180_case("c1", &c1, &[("own/hooks.h", "#define OWN_ID __COUNTER__\n")], main, &[]);
    assert!(r.refused, "c1");
    // c2 (V5). clang: here 0, dep 1.
    let c2 = format!(
        "#ifdef OWNED_HDR\n#define RO_ID __COUNTER__\n#else\n#define RO_ID 0\n#endif\n\
         enum {{ e = RO_ID }};\n{read}"
    );
    let r = r180_case("c2", &c2, &[("own/hooks.h", "#define OWNED_HDR\n")], main, &[]);
    assert!(r.refused, "c2");
    // c3 (V6). clang: here (-DCNT=__COUNTER__) 0, dep (-DCNT=0) 1. Design 180r3 G2 (§2.4,
    // every judged read of `__COUNTER__`): refused, not counted. P3: counted `[CNT]`.
    let c3 = format!("enum {{ e = CNT }};\n{read}");
    let r = r180_case("c3", &c3, &[], None, &[b"-DCNT=__COUNTER__"]);
    assert!(r.refused, "c3");
    assert!(r.sites.is_empty(), "c3: {:?}", r.sites);
    // Control: a read-only expansion before. clang: here 0, dep 0 (same). Design 180r3 G2:
    // refused all the same (§2.4, every judged `__COUNTER__` read). P3: not refused.
    let ctl = format!("enum {{ e = __COUNTER__ }};\n{read}");
    let r = r180_case("c0", &ctl, &[], None, &[]);
    assert!(r.refused && r.sites.is_empty(), "c0: {:?}", r.sites);
}

/// Design 180r §0.3: a `push_macro`/`pop_macro` operand is macro-expanded,
/// so an owned macro chooses which name is pushed or popped: `#pragma
/// push_macro(S)` (`r05`; only the pop, V8 `b1`; interim (B), mutant M8)
/// and `_Pragma(S)` (`r06`; interim (A)).
#[test]
fn wp180r_rule2_pragma_operand_from_owned_macro_refused() {
    let main = Some(R180_HOOKS_MAIN);
    let hooks = [("own/hooks.h", "#define S \"M\"\n")];
    // r05. clang: here 0, dep (-DS="X") 1.
    let r05 = "#define M 1\n#pragma push_macro(S)\n#undef M\n#define M 2\n#pragma pop_macro(S)\n\
               #if M == 2\n";
    let r = r180_case("r05", r05, &hooks, main, &[]);
    assert!(r.refused, "r05 (M8)");
    // b1 (V8). clang: here 0, dep (-DS="X") 1.
    let b1 =
        format!("#define M 1\n{}#define M 2\n#pragma pop_macro(S)\n#if M == 2\n", r180_push("M"));
    let r = r180_case("b1", &b1, &hooks, main, &[]);
    assert!(r.refused, "b1 (M8)");
    // r06. clang: here 0, dep (-DS="push_macro(\"X\")") 1.
    let r06 =
        format!("#define M 1\n_Pragma(S)\n#undef M\n#define M 2\n{}#if M == 2\n", r180_pop("M"));
    let hooks6 = [("own/hooks.h", "#define S \"push_macro(\\\"M\\\")\"\n")];
    let r = r180_case("r06", &r06, &hooks6, main, &[]);
    assert!(r.refused, "r06");
    // Control: the same lines with a string operand. clang: same.
    let ctl = format!(
        "#define M 1\n{}#undef M\n#define M 2\n{}#if M == 2\n",
        r180_push("M"),
        r180_pop("M")
    );
    // Design 180r3 G1 (§2.4): `M` is evented, so the judged read is refused, an
    // over-refusal (clang: same). P3: not refused.
    let r = r180_case("r05-ctl", &ctl, &hooks, main, &[]);
    assert!(r.refused, "control (design 180r3 over-refusal)");
}

/// Re-check h, WA-h2, and design 180r §4: a stack event run by `_Pragma` or
/// with a macro-expanded operand, its name or its existence chosen by a
/// command-line macro. Until Kiln WP-3894 records its reads, interims (A)
/// and (B) make it influenced in a read-only context, so each is refused
/// (with cause `ownership/skipped-group-reads-owned-macro`) and not counted.
/// P2 expectation for each: not refused, counted with the root named.
#[test]
fn wp180_limit_iii_pragma_operator_shift_from_cmdline_macro() {
    let (p, q) = (r180_push("M"), r180_pop("M"));
    let check = |name: &str, head: &str, argv: &[&[u8]]| {
        let r = r180_case(name, head, &[], None, argv);
        assert!(r.refused, "{name}");
        // The refused group is never counted (the `#else` of `h05`'s and
        // `h05c`'s `#ifdef A` is, as on main).
        let line = r180_line(head);
        assert!(r.sites.iter().all(|s| s.1 != line), "{name}: {:?}", r.sites);
    };
    // h05: `_Pragma` push in a macro defined under `#ifdef A`. clang: -DA 0, none 1.
    // P2: counted [A].
    check(
        "h05",
        &format!(
            "#ifdef A\n#define DOPUSH _Pragma(\"push_macro(\\\"M\\\")\")\n#else\n#define DOPUSH\n\
             #endif\n#define M 1\n{p}#define M 0\n{p}DOPUSH\n{q}{q}#if M\n"
        ),
        &[b"-DA"],
    );
    // h05b: the `_Pragma` written inside `#ifdef A`. clang: -DA 0, none 1. P2: counted [A].
    check(
        "h05b",
        &format!(
            "#define PUSHM _Pragma(\"push_macro(\\\"M\\\")\")\n#define M 1\n{p}#define M 0\n{p}\
             #ifdef A\nPUSHM\n#endif\n{q}{q}#if M\n"
        ),
        &[b"-DA"],
    );
    // h05c: a `_Pragma` pop in a derived macro. clang: -DA 0, none 1. P2: counted [A].
    check(
        "h05c",
        &format!(
            "#ifdef A\n#define DOPOP _Pragma(\"pop_macro(\\\"M\\\")\")\n#else\n#define DOPOP\n\
             #endif\n#define M 0\n{p}#define M 1\n{p}DOPOP\n{q}#if M\n"
        ),
        &[b"-DA"],
    );
    let cat = "#define CAT(a,b) a##b\n#define XCAT(a,b) CAT(a,b)\n";
    // h05d: chosen by pasting -DA=1. clang: -DA=1 0, -DA=0 1. P2: counted [A].
    check(
        "h05d",
        &format!(
            "{cat}#define PUSH_IF_1 _Pragma(\"push_macro(\\\"M\\\")\")\n#define PUSH_IF_0\n\
             #define M 1\n{p}#define M 0\n{p}XCAT(PUSH_IF_, A)\n{q}{q}#if M\n"
        ),
        &[b"-DA=1"],
    );
    // h05e: the same with a pop. clang: -DA=1 0, -DA=0 1. P2: counted [A].
    check(
        "h05e",
        &format!(
            "{cat}#define POP_IF_1 _Pragma(\"pop_macro(\\\"M\\\")\")\n#define POP_IF_0\n\
             #define M 0\n{p}#define M 1\n{p}XCAT(POP_IF_, A)\n{q}#if M\n"
        ),
        &[b"-DA=1"],
    );
    // h05f: the -D macro is the `_Pragma`. clang: 0, -DPROLOGUE= 1. P2: counted [PROLOGUE].
    check(
        "h05f",
        &format!("#define M 1\n{p}#define M 0\n{p}PROLOGUE\n{q}{q}#if M\n"),
        &[b"-DPROLOGUE=_Pragma(\"push_macro(\\\"M\\\")\")"],
    );
    // r07: `#pragma push_macro(S)` with -DS="M" (interim (B)). clang: -DS="M" 0,
    // -DS="X" 1. P2: counted [S].
    check(
        "r07",
        &format!("#define M 1\n#pragma push_macro(S)\n#undef M\n#define M 2\n{q}#if M == 2\n"),
        &[b"-DS=\"M\""],
    );
    // a1 (V13), the cost of interim (A): a read-only `_Pragma` push with no
    // owned or command-line influence. clang: here 0, dep 0 (same): an
    // over-refusal until P2, which expects it not refused and not counted.
    check(
        "a1",
        &format!(
            "#define PUSHM _Pragma(\"push_macro(\\\"M\\\")\")\n#define M 1\nPUSHM\n#define M 0\n\
             {q}#if !M\n"
        ),
        &[],
    );
}

/// Design 180r §1, rule (d′) 2 for limit (iii), was: a clean pair's
/// provenance is `cmd(q) ∪ cmd(p) ∪` the marks strictly between them.
/// Re-check h's `h01` (pops in another file), `h02` (more pops than pushes),
/// `h03`/`h03b` (`-U`), review g's `g06a`/`g06c`, and V14 `m1` were counted.
/// Design 180r3 removed the stack model: each reads an evented name in a
/// judged group, so rule (2) (d) refuses it and it is not counted (§2.4,
/// "were counted"). P3 counts each with the macros named below.
#[test]
fn wp180r_limit_iii_stack_provenance_by_matched_push() {
    let (p, q) = (r180_push("M"), r180_pop("M"));
    // h01. clang: -DA 0, none 1.
    let a_h = format!("#define M 1\n{p}#define M 0\n{p}#ifdef A\n{p}#endif\n");
    let b_h = format!("{q}{q}");
    let h01 = "#include \"a.h\"\n#include \"b.h\"\n#if M\n";
    let r = r180_case("h01", h01, &[("dep/a.h", &a_h), ("dep/b.h", &b_h)], None, &[b"-DA"]);
    assert!(r.refused && r.sites.is_empty(), "h01 (P3: [A]): {:?}", r.sites);
    // h02. clang: -DA 0, none 1.
    let h02 = format!("#define M 1\n{p}#ifdef A\n{q}#endif\n#undef M\n{q}#ifdef M\n");
    let r = r180_case("h02", &h02, &[], None, &[b"-DA"]);
    assert!(r.refused && r.sites.is_empty(), "h02 (P3: [A]): {:?}", r.sites);
    // h03 / h03b. clang: 0 with -DA, 1 without.
    let h03 = format!("{p}#define M 1\n#ifdef A\n{q}#endif\n#ifdef M\n");
    let r = r180_case("h03", &h03, &[], None, &[b"-DM=1", b"-UM", b"-DA"]);
    assert!(r.refused && r.sites.is_empty(), "h03 (P3: [A, M]): {:?}", r.sites);
    let r = r180_case("h03b", &h03, &[], None, &[b"-UM", b"-DA"]);
    assert!(r.refused && r.sites.is_empty(), "h03b (P3: [A]): {:?}", r.sites);
    // g06a: a push under -DA between. clang: -DA 0, none 1.
    let g06a = format!("#define M 1\n{p}#define M 0\n{p}#ifdef A\n{p}#endif\n{q}{q}#if M\n");
    let r = r180_case("g06a", &g06a, &[], None, &[b"-DA"]);
    assert!(r.refused && r.sites.is_empty(), "g06a (P3: [A]): {:?}", r.sites);
    // g06c: a pop under -DA between. clang: -DA 0, none 1.
    let pop_between = format!("#define M 0\n{p}#define M 1\n{p}#ifdef A\n{q}#endif\n{q}#if M\n");
    let r = r180_case("g06c", &pop_between, &[], None, &[b"-DA"]);
    assert!(r.refused && r.sites.is_empty(), "g06c (P3: [A]): {:?}", r.sites);
    // m1 (V14). clang: -DA 0, none 1.
    let m1 = format!("#define M 0\n{p}#define M 1\n#ifdef A\n{q}#endif\n#if M\n");
    let r = r180_case("m1", &m1, &[], None, &[b"-DA"]);
    assert!(r.refused && r.sites.is_empty(), "m1 (P3: [A]): {:?}", r.sites);
}

/// Re-check h, SF-h1: the named bounds of limit (iii) (`spec/verify.md`
/// §2.1). `h10`, `h12` counted, `h14` one site twice under `[A, B]`.
/// Design 180r3 refuses (and so does not count) the cases that read an
/// evented name (`h07`, `h07b`, `h04`: rule (2) (d)), a state builtin
/// (`h08` `__COUNTER__`, `h09`/`h09b` `__LINE__`, `h13` `__INCLUDE_LEVEL__`
/// through the group it influences: (f)) or pass a computed include (`g10`:
/// (g)). Were: `h07` over-counted (U2), `h07b` not counted (M4), `h08` and
/// `h13` counted, `h04` (L1), `g10` (L2), `h09`, `h09b` (L3) not counted.
#[test]
fn wp180_limit_iii_named_bounds_line_counter_balanced_shift() {
    let (p, q) = (r180_push("M"), r180_pop("M"));
    // h07 (U2). clang: -DA 0, none 0 (same).
    let h07 = format!(
        "#define M 1\n#ifdef A\n{p}#undef M\n{q}#endif\n{p}#undef M\n#define M 3\n{q}#if M == 2\n"
    );
    // Design 180r3 G1 (§2.4): refused, an over-refusal. P3: counted [A] (U2).
    let r = r180_case("h07", &h07, &[], None, &[b"-DA"]);
    assert!(r.refused && r.sites.is_empty(), "h07: {:?}", r.sites);
    // h07b. clang: -DA 0, none 0 (same).
    let h07b = format!(
        "#define M 1\n#ifdef A\n{p}{q}#endif\n#define M 2\n{p}#define M 3\n{q}#if M == 3\n"
    );
    // Design 180r3 G1 (§2.4): refused, an over-refusal. P3: not refused, not counted.
    let r = r180_case("h07b", &h07b, &[], None, &[b"-DA"]);
    assert!(r.refused && r.sites.is_empty(), "h07b: {:?}", r.sites);
    // h08. clang: -DA 0, none 1.
    let h08 = "#ifdef A\nenum { e0 = __COUNTER__ };\n#endif\n#if __COUNTER__ == 0\n";
    // Design 180r3 G2 (§2.4): refused, not counted. P3: counted [A].
    let r = r180_case("h08", h08, &[], None, &[b"-DA"]);
    assert!(r.refused && r.sites.is_empty(), "h08: {:?}", r.sites);
    // h10. clang: -DCFG="cfg_fast.h" 0, -DCFG="cfg_none.h" 1.
    let h10 = "#if !__has_include_next(CFG)\n";
    let r = r180_case("h10", h10, &[("dep/cfg_fast.h", "\n")], None, &[b"-DCFG=\"cfg_fast.h\""]);
    assert_eq!(r.sites, r180_site(h10, &["CFG"]), "h10");
    // h12. clang: as h10.
    let h12 = "#if !__has_embed(CFG)\n";
    let r = r180_case("h12", h12, &[("dep/cfg_fast.h", "x\n")], None, &[b"-DCFG=\"cfg_fast.h\""]);
    assert_eq!(r.sites, r180_site(h12, &["CFG"]), "h12");
    // h13. clang: -DA 0, none 1.
    let h13 = "#ifdef A\n#include \"wrap.h\"\n#endif\n#include \"inner.h\"\n#if !defined(DEEP)\n";
    let extra = [
        ("dep/wrap.h", "#include \"inner.h\"\n"),
        ("dep/inner.h", "#if __INCLUDE_LEVEL__ > 2\n#define DEEP 1\n#endif\n"),
    ];
    // Design 180r3 G2: inner.h's `__INCLUDE_LEVEL__` read is a hit, so the group it takes
    // (through wrap.h) is influenced, `DEEP` is defined under it, and dep.h's judged
    // `#if !defined(DEEP)` is refused (§2.4, a state-builtin read). P3: counted [A].
    let r = r180_case("h13", h13, &extra, None, &[b"-DA"]);
    assert!(r.refused, "h13: {:?}", r.sites);
    assert!(r.sites.iter().all(|s| s.0 != "dep.h" || s.1 != 5), "h13: {:?}", r.sites);
    // h04 (L1): the shift is in a group this observer skipped. clang: none 0, -DA 1.
    let h04 = format!("#define M 0\n{p}#define M 1\n{p}#ifdef A\n{p}#endif\n{q}{q}#if M\n");
    // Design 180r3 G1: refused (`M` is evented), so L1 no longer applies here. P3: L1.
    let r = r180_case("h04", &h04, &[], None, &[b"-DOTHER"]);
    assert!(r.refused && r.sites.is_empty(), "h04: {:?}", r.sites);
    // g10 (L2): `#include CFG`. clang: cfg_fast.h 0, another 1.
    let g10 = "#include CFG\n#if USE_F\n";
    let r = r180_case(
        "g10",
        g10,
        &[("dep/cfg_fast.h", "#define USE_F 0\n")],
        None,
        &[b"-DCFG=\"cfg_fast.h\""],
    );
    // Design 180r3 G3 (§2.4, a computed include in read-only text): refused, rule (2) (g).
    // P3: per Kiln's shadow; L2 for the count.
    assert!(r.refused && r.sites.is_empty(), "g10: {:?}", r.sites);
    // h09 (L3). clang: -DA 0, none 1. Design 180r3 G2 (§2.4, every judged `__LINE__` read):
    // refused, rule (2) (f). P3: L3.
    let r =
        r180_case("h09", "#ifdef A\n#line 100\n#endif\n#if __LINE__ < 50\n", &[], None, &[b"-DA"]);
    assert!(r.refused && r.sites.is_empty(), "h09: {:?}", r.sites);
    // h09b (L3). clang: -DLN=100 0, -DLN=2 1. Design 180r3 G2: refused as `h09`. P3: L3.
    let r = r180_case("h09b", "#line LN\n#if __LINE__ < 50\n", &[], None, &[b"-DLN=100"]);
    assert!(r.refused && r.sites.is_empty(), "h09b: {:?}", r.sites);
    // h14 (U5 is the report's): one site counted twice, under A then B.
    // clang: -DA -DB 0 at each inclusion, none 1 at each.
    let root = wp180_disk_case(
        "wp180r-h14",
        &[
            ("own/own.h", R180_OWN),
            ("dep/x.h", "#if V\n#include \"../own/own.h\"\nint xf(acme::T*);\n#endif\n"),
            (
                "dep/dep.h",
                "#ifdef A\n#define V 0\n#endif\n#include \"x.h\"\n#undef V\n#ifdef B\n#define V 0\n\
                 #endif\n#include \"x.h\"\nnamespace dep_ns { void k(); }\n",
            ),
            ("main.cpp", R180_MAIN),
        ],
    );
    let (out, _) = wp180_disk_digest(&root, "main.cpp", &[b"-DA", b"-DB"], |_| {});
    let x: Vec<(u64, u64, Vec<String>)> = out
        .cmdline_skipped_groups
        .iter()
        .filter(|g| g.file.ends_with(b"x.h"))
        .map(|g| (g.line, g.count, g.macros.clone()))
        .collect();
    assert_eq!(x, vec![(1, 2, vec!["A".to_owned(), "B".to_owned()])], "h14");
}

/// Design 180r §1, `PopUnmatched`: after an unfaithful pop of the name (an
/// owned pop took a read-only push), a read-only `pop_macro` with nothing
/// pushed here pops that push in the dependency's build (mutant M5). The
/// name it leaves undefined is `cleared` (`u1`), the binding it keeps is
/// `tainted` (V2 `u3`: main's behaviour, which "nothing restored" would
/// lose), and an influenced one counts as well (V3 `u4`). With no
/// unfaithful pop, nothing changed (`u2`); design 180r3 G1 refuses `u2`
/// too (`M` has a pop), a named over-refusal. `u1`, `u3`, `u4` are
/// refused by G1 now.
#[test]
fn wp180r_unmatched_pop_after_unfaithful_pop() {
    let (p, q) = (r180_push("M"), r180_pop("M"));
    let pop = [("own/pop.h", q.as_str())];
    // u1. clang: here 0, dep (no owned pop) 1.
    let u1 =
        format!("#define M 1\n{p}#include \"../own/pop.h\"\n#define M 2\n#undef M\n{q}#ifdef M\n");
    let r = r180_case("u1", &u1, &pop, None, &[]);
    assert!(r.refused, "u1 (M5)");
    // u3 (V2). clang: here 0, dep 1.
    let u3 = format!("#define M 1\n{p}#include \"../own/pop.h\"\n#define M 2\n{q}#if M != 2\n");
    let r = r180_case("u3", &u3, &pop, None, &[]);
    assert!(r.refused, "u3");
    // u4 (V3). clang: here 0, dep (-DOWN_X=1) 1.
    let u4 = format!(
        "#define M 1\n{p}#include \"../own/pop.h\"\n#define M 2\n#if OWN_X\n{q}#endif\n#if M != 2\n"
    );
    let extra = [("own/pop.h", q.as_str()), ("own/hooks.h", "#define OWN_X 1\n")];
    let r = r180_case("u4", &u4, &extra, Some(R180_HOOKS_MAIN), &[]);
    assert!(r.refused, "u4");
    // u2. clang: here 0, dep 0 (same). Design 180r3 G1 (§2.4): `M` has a pop, so it is
    // evented and the judged read is refused, an over-refusal. P3: not refused.
    let u2 = format!("#define M 1\n#undef M\n{q}#ifdef M\n");
    let r = r180_case("u2", &u2, &[], None, &[]);
    assert!(r.refused, "u2 (design 180r3 over-refusal)");
}

// ---------------------------------------------------------------------------
// WP-180 P1c, design 180r3 (`docs/design/notes/180r3-no-stack-model-interim.md`):
// the walk holds no model of the macro stack or of the counter. Bug class: an
// event only the dependency's build runs, which changes a judged decision in
// read-only text. Every case gives the count of the hidden declaration under
// clang 19 (`-E -P`), here / in the dependency's build (the owned macros'
// values there in parentheses). Proof sources: `refs/archive/review-180i`
// (`i*`, `k*`), `refs/archive/design-180r3` (`j*`, `A*`, `B*`, `C(e)`, `D`,
// `IL`, `U4`, `J1B`), Kiln's `docs/design/pp-shadow.md` §15.2 (`r1`, `r2`,
// `r7`, `r9`), and P1c's own variants (`g*v*`, `t_*`, `inf1`, `i08c`, `g4own`,
// `lim2*`, `ctl_*`; `.build/impl-180-p1c/cxx/`).

/// Hooks: `OWN_P` is function-like here and named without `(`.
const R3_FL: &str = "#define OWN_P(x) x\n";

fn r3_refused(name: &str, head: &str, extra: &[(&str, &str)], main: Option<&str>) -> R180 {
    let r = r180_case(name, head, extra, main, &[]);
    assert!(r.refused, "{name}: not refused: {:?}", r.sites);
    r
}

fn r3_accepted(name: &str, head: &str, extra: &[(&str, &str)], main: Option<&str>) {
    let r = r180_case(name, head, extra, main, &[]);
    assert!(!r.refused, "{name}: refused: {:?}", r.sites);
}

/// Design 180r3 G1 (`spec/verify.md` §2.1 rule (2) (d)): a name with any
/// `push_macro`/`pop_macro` in the unit is evented, and every judged read
/// of it is a hit. Closes the hidden stack events of review i, design 180r2
/// (`j2`, `j3`), P1b (`A(a)`, `A(c)`), design 180r3 (`A3`, `U4`) and Kiln's
/// `r1`, `r9`. P3: refused. Mutants U1, U4 (pushes only: `U4`); U5 (own-file
/// exemption) in `wp180r3_evented_name_not_exempt_for_own_file`.
#[allow(clippy::too_many_lines, reason = "one case per closed shape")]
#[test]
fn wp180r3_evented_name_read_refused() {
    let (p, q) = (r180_push("M"), r180_pop("M"));
    let hm = Some(R180_HOOKS_MAIN);
    let fl = [("own/hooks.h", R3_FL)];
    // i01: owned kill.h empties read-only PROLOGUE (a `_Pragma` push). clang 0 / 1.
    let i01 = format!(
        "#define PROLOGUE _Pragma(\"push_macro(\\\"M\\\")\")\n#define M 0\n{p}#define M 1\n{p}\
         #include \"../own/kill.h\"\nPROLOGUE\n{q}{q}#if M\n"
    );
    r3_refused("i01", &i01, &[("own/kill.h", "#undef PROLOGUE\n#define PROLOGUE\n")], None);
    // i01b: the same with a `_Pragma` pop. clang 0 / 1.
    let i01b = format!(
        "#define EPILOGUE _Pragma(\"pop_macro(\\\"M\\\")\")\n#define M 0\n{p}#define M 1\n{p}\
         #define M 2\n#include \"../own/kill.h\"\nEPILOGUE\n{q}#if M == 0\n"
    );
    r3_refused("i01b", &i01b, &[("own/kill.h", "#undef EPILOGUE\n#define EPILOGUE\n")], None);
    // i03: OWN_PROLOGUE empty here, a `_Pragma` push there. clang 0 / 1.
    let i03 = format!("#define M 0\n{p}#define M 1\n{p}OWN_PROLOGUE\n{q}{q}#if M\n");
    r3_refused("i03", &i03, &[("own/hooks.h", "#define OWN_PROLOGUE\n")], hm);
    // i09: pushes across three files, an owned one in the middle. clang 0 / 1.
    let a = format!("#define M 1\n{p}#define M 0\n{p}");
    let c = format!("{q}{q}");
    let i09 = "#include \"a.h\"\n#include \"../own/b.h\"\n#include \"c.h\"\n#if M\n";
    r3_refused("i09", i09, &[("own/b.h", &p), ("dep/a.h", &a), ("dep/c.h", &c)], None);
    // i10: a push in a read-only group skipped by an owned macro. clang 0 / 1 (-DOWN_X=0).
    let i10 = format!("#define M 0\n{p}#define M 1\n#if !OWN_X\n{p}#endif\n{q}#if M\n");
    r3_refused("i10", &i10, &[("own/hooks.h", "#define OWN_X 1\n")], hm);
    // i14 / i14b / i14c: an owned operand names X here, M there. clang 0 / 1 each.
    let s_x = [("own/hooks.h", "#define S \"X\"\n")];
    let i14 =
        format!("#define M 1\n{p}#define M 2\n#pragma push_macro(S)\n#define M 3\n{q}#if M == 2\n");
    r3_refused("i14", &i14, &s_x, hm);
    let i14b = format!("#define M 1\n{p}#define M 2\n_Pragma(S)\n#define M 3\n{q}#if M == 2\n");
    r3_refused("i14b", &i14b, &[("own/hooks.h", "#define S \"push_macro(\\\"X\\\")\"\n")], hm);
    let src_i14c = format!("#define M 1\n{p}#define M 2\n#pragma pop_macro(S)\n#if M == 1\n");
    r3_refused("i14c", &src_i14c, &s_x, hm);
    // j2 (design 180r2): an owned `#ifdef` empties PROLOGUE. clang 0 / 1 (no OWN_KILL).
    let j2 = format!(
        "#define PROLOGUE _Pragma(\"push_macro(\\\"M\\\")\")\n#define M 0\n{p}#define M 1\n{p}\
         #ifdef OWN_KILL\n#undef PROLOGUE\n#endif\nPROLOGUE\n{q}{q}#if M\n"
    );
    r3_refused("j2", &j2, &[("own/hooks.h", "#define OWN_KILL\n")], hm);
    // j3: a `_Pragma` push in an owned macro read by a read-only `#if`. clang 0 / 1
    // (OWN_F=_Pragma("push_macro(\"M\")") 1).
    let j3 = format!("#define M 0\n{p}#define M 1\n{p}#if OWN_F\n#endif\n{q}{q}#if M\n");
    r3_refused("j3", &j3, &[("own/hooks.h", "#define OWN_F 1\n")], hm);
    // A(a) (P1b `v_fl`): OWN_P function-like here; there an object-like macro running a push.
    // clang 0 / 1 (OWN_P=_Pragma("push_macro(\"M\")") q).
    let aa = format!("#define M 0\n{p}#define M 1\n{p}int (OWN_P);\n{q}{q}#if M\n");
    r3_refused("A(a)", &aa, &fl, hm);
    // A(c) (`v_flc`): the same through a read-only function-like macro. clang 0 / 1.
    let ac = format!(
        "#define RO_ID(x) x\n#define M 0\n{p}#define M 1\n{p}int RO_ID(OWN_P);\n{q}{q}#if M\n"
    );
    r3_refused("A(c)", &ac, &fl, hm);
    // A3 (`a2/dep3.h`): `#pragma push_macro(OWN_P)`, ignored here. clang 0 / 1 (OWN_P="M").
    let a3 = format!(
        "#define M 0\n{p}#undef M\n#define M 1\n#pragma push_macro(OWN_P)\n#undef M\n#define M 2\n\
         {q}#if M == 1\n"
    );
    r3_refused("A3", &a3, &fl, hm);
    // U4 (`u4/dep.h`): only the pop is visible. clang 0 / 1.
    let u4 = format!("#define M 0\nint (OWN_P);\n#undef M\n#define M 1\n{q}#if !M\n");
    r3_refused("U4", &u4, &fl, hm);
    // Kiln r1: a push swallowed as an argument there (OWN_HOOK=IGNORE). clang 0 / 1.
    let r1 = format!(
        "#define IGNORE(x)\n#define PUSH _Pragma(\"push_macro(\\\"M\\\")\")\n#define M 0\n{p}\
         #undef M\n#define M 1\nOWN_HOOK (PUSH)\n#undef M\n#define M 2\n{q}#if M != 1\n"
    );
    r3_refused("r1", &r1, &[("own/hooks.h", "#define OWN_HOOK\n")], hm);
    // Kiln r9: a push in an `#elif` that is `NotEvaluated` here. clang 0 / 1 (OWN_X=0).
    let r9 = format!(
        "#define PUSH_M_AND_1 _Pragma(\"push_macro(\\\"M\\\")\") 1\n#define M 0\n{p}#define M 1\n\
         {p}#if OWN_X\n#elif PUSH_M_AND_1\n#endif\n{q}{q}#if M\n"
    );
    r3_refused("r9", &r9, &[("own/hooks.h", "#define OWN_X 1\n")], hm);
    // g1v1 (P1c): a visible push, its pop hidden in OWN_HOOK there. clang 0 / 1
    // (OWN_HOOK=_Pragma("pop_macro(\"M\")")).
    let g1v1 = format!("#define M 0\n{p}#undef M\n#define M 1\nOWN_HOOK\n#if !M\n");
    r3_refused("g1v1", &g1v1, &[("own/hooks.h", "#define OWN_HOOK\n")], hm);
    // g1v2 (P1c): hooks push and pop around a redefinition there; the only visible
    // event is a push after the read (the walk reads no order). clang 0 / 1.
    let g1v2 = "#define M 1\nOWN_HOOK1\n#undef M\n#define M 2\nOWN_HOOK2\n#if M == 1\n";
    let main_late = "#include \"own/hooks.h\"\n#include \"own/own.h\"\n#include \"dep/dep.h\"\n\
                     #include \"dep/late.h\"\nint u(acme::T* p) { return p->v; }\n";
    let hooks2 = "#define OWN_HOOK1\n#define OWN_HOOK2\n";
    r3_refused("g1v2", g1v2, &[("own/hooks.h", hooks2), ("dep/late.h", &p)], Some(main_late));
}

/// Design 180r3 G1 for every kind of read: `Tested` (`#ifdef`, `defined`),
/// `Left` (a function-like `M` named without `(`) and a read through
/// another macro, each with an `A(a)` body. clang 0 / 1 each
/// (`t_*`). P3: refused. Mutant U2 (`Expanded` only).
#[test]
fn wp180r3_evented_name_tested_left_or_chained_refused() {
    let (p, q) = (r180_push("M"), r180_pop("M"));
    let hm = Some(R180_HOOKS_MAIN);
    let fl = [("own/hooks.h", R3_FL)];
    let body = format!("{p}#define M 1\n{p}int (OWN_P);\n{q}{q}");
    r3_refused("t_ifdef", &format!("{body}#ifdef M\n"), &fl, hm);
    r3_refused("t_defined", &format!("{body}#if defined(M)\n"), &fl, hm);
    let chained = format!("#define FOO M\n#define M 0\n{body}#if FOO\n");
    r3_refused("t_chained", &chained, &fl, hm);
    let left = format!("#define M(x) x\n{p}#undef M\n#define M 1\n{p}int (OWN_P);\n{q}{q}#if M\n");
    r3_refused("t_left", &left, &fl, hm);
}

/// Design 180r3 G1: a hit makes its taken group influenced, so a definition
/// under it is influenced. `#if M` is taken here and skipped there; the
/// `FEATURE` it defines hides the tail. clang 0 / 1 (`inf1`). P3: refused.
/// Mutant U3 (refuses but does not influence).
#[test]
fn wp180r3_evented_read_influences_its_taken_group() {
    let (p, q) = (r180_push("M"), r180_pop("M"));
    let inf1 = format!(
        "#define M 1\n{p}#define M 0\n{p}int (OWN_P);\n{q}{q}#if M\n#define FEATURE 1\n#endif\n\
         #if !FEATURE\n"
    );
    r3_refused("inf1", &inf1, &[("own/hooks.h", R3_FL)], Some(R180_HOOKS_MAIN));
}

/// Design 180r3 G2 (`spec/verify.md` §2.1 rule (2) (f)): a judged read of
/// Kiln's builtin `__COUNTER__`, `__LINE__` or `__INCLUDE_LEVEL__` is a hit.
/// P3: refused, except `i05`, `i05b`, `i05c`, `i17` (not refused). Mutants
/// U6 (`__LINE__`: `i07b`, `g2v1`), U7 (`__INCLUDE_LEVEL__`: `IL`, `g2v2`).
#[test]
fn wp180r3_state_builtin_reads_refused() {
    let hm = Some(R180_HOOKS_MAIN);
    let fl = [("own/hooks.h", R3_FL)];
    let cnt = [("own/hooks.h", "enum { own_e = __COUNTER__ };\n")];
    // i02: owned kill.h redefines read-only ID (= __COUNTER__) to 0. clang 0 / 1.
    let i02 = "#define ID __COUNTER__\n#include \"../own/kill.h\"\nenum { e = ID };\n\
               #if __COUNTER__ != 0\n";
    r3_refused("i02", i02, &[("own/kill.h", "#undef ID\n#define ID 0\n")], None);
    // i04: OWN_ID is 0 here, __COUNTER__ there. clang 0 / 1.
    let i04 = "enum { e = OWN_ID };\n#if __COUNTER__ == 1\n";
    r3_refused("i04", i04, &[("own/hooks.h", "#define OWN_ID 0\n")], hm);
    // i05, i05b, i05c: after an owned expansion, through macros. clang 0 / 1.
    r3_refused("i05", "#define C1 __COUNTER__\n#define C2 C1\n#if C2 == 0\n", &cnt, hm);
    r3_refused("i05b", "#if defined(__COUNTER__) && __COUNTER__ == 0\n", &cnt, hm);
    r3_refused("i05c", "#define F(x) x\n#if F(__COUNTER__) == 0\n", &cnt, hm);
    // i06: __COUNTER__ produced by a binding an owned push shifted. clang 0 / 1.
    let (pi, qi) = (r180_push("ID"), r180_pop("ID"));
    let i06 = format!(
        "#define ID 0\n{pi}#undef ID\n#define ID __COUNTER__\n{pi}#include \"../own/shift.h\"\n\
         {qi}{qi}enum {{ e = ID }};\n#if __COUNTER__ == 0\n"
    );
    r3_refused("i06", &i06, &[("own/shift.h", &pi)], None);
    // i07: `#line` under an influenced group. clang 0 / 1 (OWN_X=0).
    let i07 = "#if OWN_X\n#line 100\n#endif\n#if __LINE__ < 50\n";
    r3_refused("i07", i07, &[("own/hooks.h", "#define OWN_X 1\n")], hm);
    // i07b: `#line OWN_LN`. clang 0 / 1 (OWN_LN=2).
    let ln = [("own/hooks.h", "#define OWN_LN 100\n")];
    r3_refused("i07b", "#line OWN_LN\n#if __LINE__ < 50\n", &ln, hm);
    // g2v1 (P1c): `__LINE__` through a function-like macro. clang 0 / 1 (OWN_LN=2).
    r3_refused("g2v1", "#line OWN_LN\n#define F(x) x\n#if F(__LINE__) < 50\n", &ln, hm);
    // IL (design 180r3 `il/`): an owned header includes dep.h one level deeper.
    // clang 0 / 1 (the dependency's build includes dep.h from its main file).
    let wrap_main =
        "#include \"own/own.h\"\n#include \"own/wrap.h\"\nint u(acme::T* p) { return p->v; }\n";
    let wrap = [("own/wrap.h", "#include \"../dep/dep.h\"\n")];
    r3_refused("IL", "#if __INCLUDE_LEVEL__ < 2\n", &wrap, Some(wrap_main));
    // g2v2 (P1c): `__INCLUDE_LEVEL__` through two macros. clang 0 / 1.
    let g2v2 = "#define LVL __INCLUDE_LEVEL__\n#define DEPTH LVL\n#if DEPTH < 2\n";
    r3_refused("g2v2", g2v2, &wrap, Some(wrap_main));
    // Kiln r2: an `#elif __COUNTER__` evaluated here only. clang 0 / 1 (OWN_X=1).
    let r2 = "#if OWN_X\n#elif __COUNTER__ >= 0\n#endif\n#if __COUNTER__ == 0\n";
    r3_refused("r2", r2, &[("own/hooks.h", "#define OWN_X 0\n")], hm);
    // i17: the counter advanced by an owned macro inside a read-only `#if`. clang 0 / 1.
    let i17 = "#if OWN_ID >= 0\n#endif\n#if __COUNTER__ == 0\n";
    r3_refused("i17", i17, &[("own/hooks.h", "#define OWN_ID __COUNTER__\n")], hm);
    // g2v3 (P1c): OWN_P function-like here, __COUNTER__ there. clang 0 / 1.
    r3_refused("g2v3", "int (OWN_P);\n#if __COUNTER__ != 0\n", &fl, hm);
}

/// P1c fix round, WA-2 (`spec/verify.md` §2.1 rule (2) (f)): `#line`
/// sets `__FILE__` and `__FILE_NAME__` as well as `__LINE__`, so a judged
/// read of either is a G2 hit. Review P1c `g2_line_file` (`#line 1
/// OWN_FILE`), `g2_line_file_ev` (an evented name as the `#line` operand),
/// `g2_line_file_infl` (`#line` under an influenced group), and P1c's own
/// variants `v2_file_strmacro` (`__FILE__` named through a string macro in
/// `__has_include`) and `v2_file_name` (`__FILE_NAME__` in
/// `__has_include`). clang 0 / 1 each (`.build/review-180-p1c/cxx/`,
/// `.build/impl-180-p1c/fr1/cxx/`; `OWN_FILE="b.h"`, `OWN_X=0` there).
/// `v2_base_file` (P1c): a `#line` in the owned main file renames
/// `__BASE_FILE__` for every later read; clang 0 / 1 (the dependency's
/// build has no such `#line`). P3: refused. Mutants `File`, `FileName`,
/// `BaseFile` missing.
#[test]
fn wp180r3_line_file_state_reads_refused() {
    let hm = Some(R180_HOOKS_MAIN);
    let b = ("dep/b.h", "");
    let of = [("own/hooks.h", "#define OWN_FILE \"nonexist.h\"\n"), b];
    r3_refused("g2_line_file", "#line 1 OWN_FILE\n#if __has_include(__FILE__)\n", &of, hm);
    let ev = format!(
        "#define FN \"b.h\"\n{}#undef FN\n#define FN \"nonexist.h\"\nOWN_HOOK\n#line 1 FN\n\
         #if __has_include(__FILE__)\n",
        r180_push("FN")
    );
    r3_refused("g2_line_file_ev", &ev, &[("own/hooks.h", "#define OWN_HOOK\n"), b], hm);
    let infl = "#if OWN_X\n#line 1 \"nonexist.h\"\n#else\n#line 1 \"b.h\"\n#endif\n\
                #if __has_include(__FILE__)\n";
    r3_refused("g2_line_file_infl", infl, &[("own/hooks.h", "#define OWN_X 1\n"), b], hm);
    let strm = "#line 1 OWN_FILE\n#define F __FILE__\n#if __has_include(F)\n";
    r3_refused("v2_file_strmacro", strm, &of, hm);
    r3_refused("v2_file_name", "#line 1 OWN_FILE\n#if __has_include(__FILE_NAME__)\n", &of, hm);
    let bmain = "#line 1 \"b.h\"\n#include \"own/own.h\"\n#include \"dep/dep.h\"\n\
                 int u(acme::T* p) { return p->v; }\n";
    r3_refused("v2_base_file", "#if !__has_include(__BASE_FILE__)\n", &[b], Some(bmain));
}

/// Design 180r3 G3 (`spec/verify.md` §2.1 rule (2) (g)): an inclusion
/// directive in a read-only context with a macro-expanded operand, or
/// malformed, refuses the unit, its opener naming the directive. The
/// operand is not judged. P3: refused. Mutants U8 (G3 off), U9 (only an
/// operand whose definition is not read-only: `C(e)`), U10 (`Malformed`
/// ignored: `r7`).
#[test]
fn wp180r3_computed_include_in_ro_context_refused() {
    let hm = Some(R180_HOOKS_MAIN);
    let ab = [("dep/a.h", ""), ("dep/b.h", "#define FEATURE 1\n")];
    // j5 (design 180r2): `#include OWN_HDR` entering an empty header here, a push there.
    // clang 0 / 1 (OWN_HDR="j5_push.h").
    let (p, q) = (r180_push("M"), r180_pop("M"));
    let j5 = format!("#define M 0\n{p}#define M 1\n{p}#include OWN_HDR\n{q}{q}#if M\n");
    let hooks = [("own/hooks.h", "#define OWN_HDR \"j5_empty.h\"\n"), ("dep/j5_empty.h", "")];
    r3_refused("j5", &j5, &hooks, hm);
    // B(f) (P1b `depf.h`): `#include OWN_HDR`. clang 0 / 1 (OWN_HDR="a.h").
    let hooks = [
        ("own/hooks.h", "#define OWN_HDR \"b2.h\"\n"),
        ("dep/a.h", ""),
        ("dep/b2.h", "#define FEATURE 1\n"),
    ];
    let r = r3_refused("B(f)", "#include OWN_HDR\n#if !FEATURE\n", &hooks, hm);
    assert_eq!(r.opener, Some(("dep.h".to_owned(), 1)), "B(f) names the directive");
    // B3 (design 180r3): the operand defined under an influenced group. clang 0 / 1 (OWN_X=0).
    let b3 = "#if OWN_X\n#define HDR \"b.h\"\n#else\n#define HDR \"a.h\"\n#endif\n#include HDR\n\
              #if !FEATURE\n";
    let hooks = [("own/hooks.h", "#define OWN_X 1\n"), ab[0], ab[1]];
    r3_refused("B3", b3, &hooks, hm);
    // C(e) (P1b `vinc/dep/dep.h`): a read-only operand an owned push shifted, so the
    // read-only pops restore another header name here. clang 0 / 1 (own/shift.h empty there).
    // Mutant U9 (only an operand whose definition is not read-only) accepts it.
    let (ph, qh) = (r180_push("HDR"), r180_pop("HDR"));
    let ce = format!(
        "#define HDR \"a.h\"\n{ph}#undef HDR\n#define HDR \"b.h\"\n{ph}#include \"../own/shift.h\"\n\
         {qh}{qh}#include HDR\n#if !FEATURE\n"
    );
    r3_refused("C(e)", &ce, &[("own/shift.h", ph.as_str()), ab[0], ab[1]], None);
    // Kiln r7: an influenced `#undef` of the operand makes the inclusion `Malformed`.
    // clang 0 / 1 (KILL undefined).
    let r7 = "#define H \"x.h\"\n#ifdef KILL\n#undef H\n#endif\n#include H\n#if FEATURE\n";
    let hooks = [("own/hooks.h", "#define KILL\n"), ("dep/x.h", "#define FEATURE 1\n")];
    r3_refused("r7", r7, &hooks, hm);
    // g3v1 (P1c): `#import HDR`. clang 0 / 1 (OWN_X=0).
    let g3v1 = "#if OWN_X\n#define HDR \"b.h\"\n#else\n#define HDR \"a.h\"\n#endif\n#import HDR\n\
                #if !FEATURE\n";
    let hooks = [("own/hooks.h", "#define OWN_X 1\n"), ab[0], ab[1]];
    r3_refused("g3v1", g3v1, &hooks, hm);
    // g3v2 (P1c): a stringized operand. clang 0 / 1 (OWN_NAME=a).
    let g3v2 =
        "#define STR(x) #x\n#define XSTR(x) STR(x)\n#include XSTR(OWN_NAME.h)\n#if !FEATURE\n";
    let hooks = [("own/hooks.h", "#define OWN_NAME b\n"), ab[0], ab[1]];
    let r = r3_refused("g3v2", g3v2, &hooks, hm);
    assert_eq!(r.opener, Some(("dep.h".to_owned(), 3)), "g3v2 names the directive");
}

/// Design 180r3 G3's controls: a computed inclusion in an owned file
/// entering a read-only header is not refused (P3: not refused; mutant
/// U11); a read-only one with a clean read-only operand is refused, an
/// over-refusal (clang 0 / 0, `ctl_ro`; P3: not refused).
#[test]
fn wp180r3_computed_include_controls() {
    let main = "#define DEP_HDR \"dep/dep.h\"\n#include \"own/own.h\"\n#include DEP_HDR\n\
                int u(acme::T* p) { return p->v; }\n";
    r3_accepted("ctl_owned", "#ifdef NOPE\n", &[], Some(main));
    let ctl_ro = "#define H \"x.h\"\n#include H\n#ifdef NOPE\n";
    r3_refused("ctl_ro", ctl_ro, &[("dep/x.h", "")], None);
}

/// Design 180r3 G4 (`spec/verify.md` §2.1 rule (2) (h)): a read-only
/// header skipped by its guard in a read-only context, the guard being
/// disturbed (evented, or ever defined or undefined by an owned or
/// influenced directive), refuses the unit. `i08` is closed by G1 (the
/// guard's `#ifndef` is judged); `i08b`, `i08c`, `g4own`, `g4v1` by G4.
/// P3: refused; the control is not refused. Mutants U12 (G4 off), U13
/// (`ever` cleared by a clean `#define`: `i08b`, whose dep.h defines the
/// guard cleanly between its pushes), U14 (owned skipped files: the owned
/// control).
#[test]
fn wp180r3_guard_skip_of_disturbed_guard_refused() {
    let (pg, qg) = (r180_push("DEP_G"), r180_pop("DEP_G"));
    let refused = |name: &str, dep: &str, extra: &[(&str, &str)], main: Option<&str>| {
        let r = r180_whole(name, dep, extra, main, &[]);
        assert!(r.refused, "{name}: not refused: {:?}", r.sites);
        r
    };
    let g_pass = "#ifndef DEP_G\n#define DEP_G\n#if PASS == 2\n#include \"../own/own.h\"\n\
                  int dep_f(acme::T*);\n#endif\n#endif\n";
    // i08: the guard restored by an owned push. clang 0 / 1.
    let g =
        "#ifndef DEP_G\n#define DEP_G\n#include \"../own/own.h\"\nint dep_f(acme::T*);\n#endif\n";
    let i08 =
        format!("{pg}#define DEP_G\n{pg}#include \"../own/shift.h\"\n{qg}{qg}#include \"g.h\"\n");
    refused("i08", &i08, &[("own/shift.h", &pg), ("dep/g.h", g)], None);
    // i08b: the same on re-entry, skipped by the guard. clang 0 / 1.
    let i08b = format!(
        "#define PASS 1\n#include \"g.h\"\n#undef PASS\n#define PASS 2\n#undef DEP_G\n{pg}\
         #define DEP_G\n{pg}#include \"../own/shift.h\"\n{qg}{qg}#include \"g.h\"\n"
    );
    refused("i08b", &i08b, &[("own/shift.h", &pg), ("dep/g.h", g_pass)], None);
    // i08c (P1c): no conditional decides the difference, only the skipped re-entry.
    // clang 0 / 1 (`t/i08c`).
    let g_body = "#ifndef DEP_G\n#define DEP_G\nDEP_BODY\n#endif\n";
    let src_i08c = format!(
        "#define DEP_BODY\n#include \"g.h\"\n#undef DEP_BODY\n#define DEP_BODY int dep_f(acme::T*);\n\
         #undef DEP_G\n{pg}#define DEP_G\n{pg}#include \"../own/shift.h\"\n{qg}{qg}#include \"g.h\"\n"
    );
    let r = refused("i08c", &src_i08c, &[("own/shift.h", &pg), ("dep/g.h", g_body)], None);
    assert_eq!(r.opener, Some(("dep.h".to_owned(), 12)), "i08c names the directive");
    // g4own (P1c): an owned `#define` of the guard between a read-only `#undef` and
    // the second inclusion. clang 0 / 1 (`t/g4own`, def_g.h empty there).
    let g4own = "#define PASS 1\n#include \"g.h\"\n#undef PASS\n#define PASS 2\n#undef DEP_G\n\
                 #include \"../own/def_g.h\"\n#include \"g.h\"\n";
    refused("g4own", g4own, &[("own/def_g.h", "#define DEP_G\n"), ("dep/g.h", g_pass)], None);
    // g4v1 (P1c): an influenced `#define` of the guard. clang 0 / 1 (OWN_X=0).
    let g4v1 = "#define PASS 1\n#include \"g.h\"\n#undef PASS\n#define PASS 2\n#undef DEP_G\n\
                #if OWN_X\n#define DEP_G\n#endif\n#include \"g.h\"\n";
    let hooks = [("own/hooks.h", "#define OWN_X 1\n"), ("dep/g.h", g_pass)];
    refused("g4v1", g4v1, &hooks, Some(R180_HOOKS_MAIN));
    // Control: a clean guard skip. clang 0 / 0 (`t/g4ctl`).
    let ctl = "#define PASS 1\n#include \"g.h\"\n#undef PASS\n#define PASS 2\n#include \"g.h\"\n";
    let r = r180_whole("g4ctl", ctl, &[("dep/g.h", g_pass)], None, &[]);
    assert!(!r.refused, "g4ctl: {:?}", r.sites);
    // Control: an owned header skipped by its guard in read-only text, the guard
    // disturbed by an owned `#define`. Not read-only: not G4's.
    let og = "#ifndef OG\n#define OG\nnamespace og {}\n#endif\n";
    let main = "#include \"own/own.h\"\n#include \"own/og.h\"\n#undef OG\n#define OG\n\
                #include \"dep/dep.h\"\nint u(acme::T* p) { return p->v; }\n";
    let r = r180_case(
        "g4own-ctl",
        "#include \"../own/og.h\"\n#ifdef NOPE\n",
        &[("own/og.h", og)],
        Some(main),
        &[],
    );
    assert!(!r.refused, "g4own-ctl: {:?}", r.sites);
}

/// P1c fix round, WA-1 (`spec/verify.md` §2.1 rule (2) (h)): G4 extended to
/// `#pragma once` and `#import` skips. A read-only file entered under an
/// influenced group (here only) and later skipped as once-included or
/// already imported, in a read-only context, is entered in the dependency's
/// build: the unit is refused, its opener the skipped inclusion. Review P1c
/// `g4_once_ev`, `g4_once_own`, `g4_import_ev` (clang 0 / 1 each,
/// `.build/review-180-p1c/cxx/`), and P1c's own variants (clang 0 / 1 each,
/// `.build/impl-180-p1c/fr1/cxx/`): `v1_once_nested` (the once file entered
/// two levels down, through a read-only header), `v1_owned_path` (the once
/// file entered through an owned header). `v1_inc_then_import` is a Kiln
/// defect (`wp180r3_import_after_include_kiln_defect`). Control `once_ctl`: a clean double
/// once inclusion, clang 0 / 0, accepted. P3: refused (Kiln's shadow).
/// Mutants G4-once off, Inc marking off.
#[test]
fn wp180r3_once_or_import_skip_after_influenced_entry_refused() {
    let (p, hm) = (r180_push("M"), Some(R180_HOOKS_MAIN));
    let hk = ("own/hooks.h", "#define OWN_HOOK\n");
    let x = ("own/hooks.h", "#define OWN_X 1\n");
    let op =
        "#pragma once\n#if PASS == 2\n#include \"../own/own.h\"\nint dep_f(acme::T*);\n#endif\n";
    let ip = "#if PASS == 2\n#include \"../own/own.h\"\nint dep_f(acme::T*);\n#endif\n";
    let ev = format!("#define M 1\n{p}#undef M\n#define M 0\nOWN_HOOK\n");
    let refused = |name: &str, dep: &str, extra: &[(&str, &str)], line: u64| {
        let r = r180_whole(name, dep, extra, hm, &[]);
        assert!(r.refused, "{name}: not refused: {:?}", r.sites);
        assert_eq!(r.opener, Some(("dep.h".to_owned(), line)), "{name}: the skipped inclusion");
    };
    let two = |first: &str, second: &str| {
        format!(
            "{ev}#define PASS 1\n#if !M\n#{first}\n#endif\n#undef PASS\n#define PASS 2\n\
             #{second}\n"
        )
    };
    refused("g4_once_ev", &two("include \"o.h\"", "include \"o.h\""), &[hk, ("dep/o.h", op)], 12);
    let own = "#define PASS 1\n#if OWN_X\n#include \"o.h\"\n#endif\n#undef PASS\n#define PASS 2\n\
               #include \"o.h\"\n";
    refused("g4_once_own", own, &[x, ("dep/o.h", op)], 7);
    refused("g4_import_ev", &two("import \"i.h\"", "import \"i.h\""), &[hk, ("dep/i.h", ip)], 12);
    let nested = two("include \"mid.h\"", "include \"o.h\"");
    refused(
        "v1_once_nested",
        &nested,
        &[hk, ("dep/o.h", op), ("dep/mid.h", "#include \"o.h\"\n")],
        12,
    );
    let owned = two("include \"../own/w.h\"", "include \"o.h\"");
    refused(
        "v1_owned_path",
        &owned,
        &[hk, ("dep/o.h", op), ("own/w.h", "#include \"../dep/o.h\"\n")],
        12,
    );
    // Control: a clean double once inclusion. clang 0 / 0.
    let ctl = "#define PASS 1\n#include \"o.h\"\n#undef PASS\n#define PASS 2\n#include \"o.h\"\n";
    let r = r180_whole("once_ctl", ctl, &[hk, ("dep/o.h", op)], hm, &[]);
    assert!(!r.refused, "once_ctl: {:?}", r.sites);
}

/// P1c fix round, own variant `v1_inc_then_import` (clang 0 / 1,
/// `.build/impl-180-p1c/fr1/cxx/`): an `#include "i.h"` under an influenced
/// group, then `#import "i.h"`. Un-ignored in WP-233: fixed by Kiln WP-3863
/// (`bd2ce1509`, pin `7445c40de`), which records `SkippedOnce` on the
/// `#import` after an earlier `#include` (closing former ledger row 88 and
/// retiring `wp180r3_import_after_include_kiln_pin`).
#[test]
fn wp180r3_import_after_include_kiln_defect() {
    let ev = format!("#define M 1\n{}#undef M\n#define M 0\nOWN_HOOK\n", r180_push("M"));
    let dep = format!(
        "{ev}#define PASS 1\n#if !M\n#include \"i.h\"\n#endif\n#undef PASS\n#define PASS 2\n\
         #import \"i.h\"\n"
    );
    let ip = "#if PASS == 2\n#include \"../own/own.h\"\nint dep_f(acme::T*);\n#endif\n";
    let extra = [("own/hooks.h", "#define OWN_HOOK\n"), ("dep/i.h", ip)];
    let r = r180_whole("v1_inc_then_import", &dep, &extra, Some(R180_HOOKS_MAIN), &[]);
    assert!(r.refused, "v1_inc_then_import: not refused: {:?}", r.sites);
    assert_eq!(r.opener, Some(("dep.h".to_owned(), 12)), "the skipped #import");
}

/// WP-247, ledger row 89 (narrowed; `spec/verify.md` §2.1 rule (2) (h)):
/// the two shapes of WA-1's class that the P1c presence bit did not see
/// (re-check b of the P1c fix round, WA-a and WA-b; probes on
/// `review-probes/180p1cb`, `df20b399a`, `zz_review-180p1cb-cxx/`), now
/// refused. clang 19 `-E -P` count of `dep_f`, here (as written) / there
/// (the dependency's build: `OWN_HOOK` pops `M`, so `M` is 1; `OWN_X` is
/// 0):
/// - `q1g_owned_ctx_once` 0 / 1: `o.h` (`#pragma once`) is entered under
///   the influenced `#if !M` in `dep.h`; owned `own/w.h` then includes it,
///   skipped as once-included. G4 now judges a skip in any context; there
///   `w.h` enters `o.h` with `PASS == 2`.
/// - `q1g2_owned_ctx_guard` 0 / 1: the same with a guarded `g.h`.
/// - `q1e_pragma_infl` 0 / 1: `o.h`'s `#pragma once` itself sits under the
///   influenced `#if !M`; both inclusions in `dep.h` are clean, and Kiln's
///   `PpRecord::onces()`, placed in the stream, marks `o.h`; the second
///   inclusion is skipped here, entered there.
/// - `q1f_pragma_own` 0 / 1: the same with an owned `#if OWN_X`.
///
/// Mutants (WP-247): `RoGateOnce` (the once skip judged only in a
/// read-only context) and `RoGateGuard` (the guard skip likewise) fail
/// `q1g` and `q1g2`; `NoOnceMark` (the `Once` event marks nothing) fails
/// `q1e` and `q1f`.
#[test]
fn wp247_row89_once_skip_owned_ctx_or_influenced_pragma_refused() {
    let p = r180_push("M");
    let hk = ("own/hooks.h", "#define OWN_HOOK\n");
    let x = ("own/hooks.h", "#define OWN_X 1\n");
    let op =
        "#pragma once\n#if PASS == 2\n#include \"../own/own.h\"\nint dep_f(acme::T*);\n#endif\n";
    let gp = "#ifndef G_H\n#define G_H\n#if PASS == 2\n#include \"../own/own.h\"\n\
              int dep_f(acme::T*);\n#endif\n#endif\n";
    let ev = format!("#define M 1\n{p}#undef M\n#define M 0\nOWN_HOOK\n");
    let refused = |name: &str, dep: &str, extra: &[(&str, &str)], main: &str, at: (&str, u64)| {
        let r = r180_whole(name, dep, extra, Some(main), &[]);
        assert!(r.refused, "{name}: not refused: {:?}", r.sites);
        assert_eq!(r.opener, Some((at.0.to_owned(), at.1)), "{name}: the skipped inclusion");
    };
    let wmain = "#include \"own/hooks.h\"\n#include \"own/own.h\"\n#include \"dep/dep.h\"\n\
                 #include \"own/w.h\"\nint u(acme::T* p) { return p->v; }\n";
    let head = |h: &str| {
        format!(
            "{ev}#define PASS 1\n#if !M\n#include \"{h}\"\n#endif\n#undef PASS\n#define PASS 2\n"
        )
    };
    let w_o = ("own/w.h", "#include \"../dep/o.h\"\n");
    refused("q1g_owned_ctx_once", &head("o.h"), &[hk, ("dep/o.h", op), w_o], wmain, ("w.h", 1));
    let w_g = ("own/w.h", "#include \"../dep/g.h\"\n");
    refused("q1g2_owned_ctx_guard", &head("g.h"), &[hk, ("dep/g.h", gp), w_g], wmain, ("w.h", 1));
    let once_if = |c: &str| {
        format!(
            "#if {c}\n#pragma once\n#endif\n#ifdef SECOND\n#include \"../own/own.h\"\n\
             int dep_f(acme::T*);\n#endif\n#define SECOND\n"
        )
    };
    let twice = "#include \"o.h\"\n#include \"o.h\"\n";
    let infl = once_if("!M");
    let dep = format!("{ev}{twice}");
    refused("q1e_pragma_infl", &dep, &[hk, ("dep/o.h", &infl)], R180_HOOKS_MAIN, ("dep.h", 7));
    let own = once_if("OWN_X");
    refused("q1f_pragma_own", twice, &[x, ("dep/o.h", &own)], R180_HOOKS_MAIN, ("dep.h", 2));
}

/// The WP-247 fixtures shared by its variant tests: `M` evented and 0 here
/// (1 there, `OWN_HOOK` pops it); `OWN_X` 1 here (0 there); `o.h` a
/// `#pragma once` header, `i.h` an unguarded one, `g.h` a guarded one, each
/// declaring `dep_f` when `PASS == 2`; `own/w.h` an owned header included
/// last by [`wp247_wmain`].
fn wp247_ev() -> String {
    format!("#define M 1\n{}#undef M\n#define M 0\nOWN_HOOK\n", r180_push("M"))
}
const WP247_HOOK: (&str, &str) = ("own/hooks.h", "#define OWN_HOOK\n");
const WP247_X: (&str, &str) = ("own/hooks.h", "#define OWN_X 1\n");
const WP247_O: &str =
    "#pragma once\n#if PASS == 2\n#include \"../own/own.h\"\nint dep_f(acme::T*);\n#endif\n";
const WP247_I: &str = "#if PASS == 2\n#include \"../own/own.h\"\nint dep_f(acme::T*);\n#endif\n";
const WP247_G: &str = "#ifndef G_H\n#define G_H\n#if PASS == 2\n#include \"../own/own.h\"\n\
                       int dep_f(acme::T*);\n#endif\n#endif\n";
const WP247_WMAIN: &str = "#include \"own/hooks.h\"\n#include \"own/own.h\"\n\
                           #include \"dep/dep.h\"\n#include \"own/w.h\"\n\
                           int u(acme::T* p) { return p->v; }\n";
const WP247_TWICE: &str = "#include \"o.h\"\n#include \"o.h\"\n";

/// `#define PASS 1`, `inc` under `#if c`, then `PASS` 2.
fn wp247_head(c: &str, inc: &str) -> String {
    format!("#define PASS 1\n#if {c}\n#{inc}\n#endif\n#undef PASS\n#define PASS 2\n")
}

/// A `#pragma once` under `#if c`, then `dep_f` on the second entry only.
fn wp247_once_if(c: &str) -> String {
    format!(
        "#if {c}\n#pragma once\n#endif\n#ifdef SECOND\n#include \"../own/own.h\"\n\
         int dep_f(acme::T*);\n#endif\n#define SECOND\n"
    )
}

/// WP-247 variant probes of the bug class *a once or guard skip whose
/// effect depends on configuration input, accepted without a finding*,
/// each refused with its opener. clang 19 `-E -P` count of `dep_f` here /
/// there, 0 / 1 each (`.build/impl-247/cxx/proofs.txt`, generator
/// `proof.py` + `cases.py`):
/// - nested includes: `va1` (`o.h` entered through read-only `mid.h` under
///   `#if !M`, then skipped from owned `w.h`); `va2` (`o.h`'s `#pragma
///   once` under `#if OWN_X`, `o.h` entered through `mid.h`, skipped from
///   `dep.h`); `va3` (the `#if OWN_X` nested in a clean `#ifdef`);
///   `va5` (a literal `_Pragma("once")` under `#if OWN_X`);
/// - `#pragma once` inside a guarded file: `vb1` (the once under `#if
///   OWN_X` inside `O_H`'s group, with text after the guard); `vb3` (a
///   guarded `#pragma once` file entered under `#if !M`, skipped from
///   owned `w.h`);
/// - `#import`: `vd1` (`#import` under `#if !M`, then owned `#import`);
///   `vd2` (`#import` under `#if OWN_X`, then an owned `#include`);
/// - forced includes: `ve1` (`-include dep/dep.h -include own/w.h`, the
///   skip in `w.h`); `ve2` (`-include dep/o.h`: the skip is the forced
///   include line itself, in `<built-in>`); `ve3` (the same, guarded);
/// - `__has_include`: `vf1` (the owned skip under `#if
///   __has_include("../dep/o.h")`); `vf2` (`#if __has_include(OWN_HDR)`
///   around the first entry; there `OWN_HDR` names no file).
///
/// Mutants: `RoGateOnce` fails `va1`, `vb3`, `vd1`, `vd2`, `ve1`, `ve2`,
/// `vf1`; `RoGateGuard` fails `ve3`; `NoOnceMark` fails `va2`, `va3`,
/// `va5`, `vb1`.
#[test]
fn wp247_once_and_guard_skip_variants_refused() {
    let (ev, hk, x, hm) = (wp247_ev(), WP247_HOOK, WP247_X, R180_HOOKS_MAIN);
    let w_o = ("own/w.h", "#include \"../dep/o.h\"\n");
    let refused = |name: &str, dep: &str, extra: &[(&str, &str)], main: &str, argv: &[&[u8]]| {
        let r = r180_whole(name, dep, extra, Some(main), argv);
        assert!(r.refused, "{name}: not refused: {:?}", r.sites);
        r.opener.unwrap_or_else(|| panic!("{name}: no opener"))
    };
    let at = |f: &str, l: u64| (f.to_owned(), l);
    // (a) nested includes.
    let mid = ("dep/mid.h", "#include \"o.h\"\n");
    let va1 = format!("{ev}{}", wp247_head("!M", "include \"mid.h\""));
    let r = refused("va1", &va1, &[hk, ("dep/o.h", WP247_O), mid, w_o], WP247_WMAIN, &[]);
    assert_eq!(r, at("w.h", 1), "va1");
    let own = wp247_once_if("OWN_X");
    let va2 = "#include \"mid.h\"\n#include \"o.h\"\n";
    assert_eq!(refused("va2", va2, &[x, ("dep/o.h", &own), mid], hm, &[]), at("dep.h", 2));
    let va3_o =
        format!("#ifdef CLEAN\n{}", own.replacen("#ifdef SECOND", "#endif\n#ifdef SECOND", 1));
    let va3 = format!("#define CLEAN\n{WP247_TWICE}");
    assert_eq!(refused("va3", &va3, &[x, ("dep/o.h", &va3_o)], hm, &[]), at("dep.h", 3));
    let va5_o = own.replace("#pragma once", "_Pragma(\"once\")");
    let r = refused("va5", WP247_TWICE, &[x, ("dep/o.h", &va5_o)], hm, &[]);
    assert_eq!(r, at("dep.h", 2), "va5");
    // (b) `#pragma once` inside a guarded file.
    let once_in_guard = "#ifndef O_H\n#define O_H\n#if OWN_X\n#pragma once\n#endif\n#endif\n\
                 #ifdef SECOND\n#include \"../own/own.h\"\nint dep_f(acme::T*);\n#endif\n\
                 #define SECOND\n";
    let r = refused("vb1", WP247_TWICE, &[x, ("dep/o.h", once_in_guard)], hm, &[]);
    assert_eq!(r, at("dep.h", 2), "vb1");
    let guarded_once = "#ifndef O_H\n#define O_H\n#pragma once\n#if PASS == 2\n#include \"../own/own.h\"\n\
                 int dep_f(acme::T*);\n#endif\n#endif\n";
    let vb3 = format!("{ev}{}", wp247_head("!M", "include \"o.h\""));
    let r = refused("vb3", &vb3, &[hk, ("dep/o.h", guarded_once), w_o], WP247_WMAIN, &[]);
    assert_eq!(r, at("w.h", 1), "vb3");
    // (d) `#import`.
    let vd1 = format!("{ev}{}", wp247_head("!M", "import \"i.h\""));
    let w_imp = ("own/w.h", "#import \"../dep/i.h\"\n");
    let r = refused("vd1", &vd1, &[hk, ("dep/i.h", WP247_I), w_imp], WP247_WMAIN, &[]);
    assert_eq!(r, at("w.h", 1), "vd1");
    let vd2 = wp247_head("OWN_X", "import \"i.h\"");
    let w_inc = ("own/w.h", "#include \"../dep/i.h\"\n");
    let r = refused("vd2", &vd2, &[x, ("dep/i.h", WP247_I), w_inc], WP247_WMAIN, &[]);
    assert_eq!(r, at("w.h", 1), "vd2");
    // (e) forced includes; the main file includes only the owned type.
    let fmain = "#include \"own/own.h\"\nint u(acme::T* p) { return p->v; }\n";
    let pre: [&[u8]; 4] = [b"-include", b"own/hooks.h", b"-include", b"dep/dep.h"];
    let head_o = format!("{ev}{}", wp247_head("!M", "include \"o.h\""));
    let argv = [&pre[..], &[b"-include", b"own/w.h"]].concat();
    let r = refused("ve1", &head_o, &[hk, ("dep/o.h", WP247_O), w_o], fmain, &argv);
    assert_eq!(r, at("w.h", 1), "ve1");
    let argv = [&pre[..], &[b"-include", b"dep/o.h"]].concat();
    let r = refused("ve2", &head_o, &[hk, ("dep/o.h", WP247_O)], fmain, &argv);
    assert_eq!(r.0, "<built-in>", "ve2: the forced include line: {r:?}");
    let head_g = format!("{ev}{}", wp247_head("!M", "include \"g.h\""));
    let argv = [&pre[..], &[b"-include", b"dep/g.h"]].concat();
    let r = refused("ve3", &head_g, &[hk, ("dep/g.h", WP247_G)], fmain, &argv);
    assert_eq!(r.0, "<built-in>", "ve3: the forced include line: {r:?}");
    // (f) `__has_include` around the inclusion.
    let w_has = ("own/w.h", "#if __has_include(\"../dep/o.h\")\n#include \"../dep/o.h\"\n#endif\n");
    let r = refused("vf1", &head_o, &[hk, ("dep/o.h", WP247_O), w_has], WP247_WMAIN, &[]);
    assert_eq!(r, at("w.h", 2), "vf1");
    let vf2 =
        format!("{}#include \"o.h\"\n", wp247_head("__has_include(OWN_HDR)", "include \"o.h\""));
    let hdr = ("own/hooks.h", "#define OWN_HDR \"o.h\"\n");
    assert_eq!(refused("vf2", &vf2, &[hdr, ("dep/o.h", WP247_O)], hm, &[]), at("dep.h", 7));
}

/// WP-247 controls: clean once, guard and `#import` skips, made from owned
/// code, a forced include or read-only code, stay accepted (clang 19 0 / 0
/// each): `vk1` (owned `w.h` skips a once file entered under a taken clean
/// `#if 1`), `vk2` (the same, guarded), `vk3` (a `#pragma once` under a
/// clean `#if 1`, included twice), `vd3` (a clean `#import`, then an owned
/// one), `ve4` (a forced `-include dep/o.h` after a clean entry), `vf3`
/// (`__has_include("o.h")` around a clean entry). Named over-refusals
/// (0 / 0, refused): `vb2` (the once under `#if OWN_X` inside a guard
/// that covers the whole file: Kiln reports the second inclusion a once
/// skip, which the guard would have skipped there anyway) and `va4` (a
/// once file first entered through `mid.h` under `#if OWN_X`, whose first
/// entry there declares nothing either; refused by WA-1's entry mark
/// before WP-247). Fix round 1 (finding 3) adds two more named
/// over-refusals, clang 1 / 1 each, refused at `w.h:1` (an influenced
/// entry followed by an owned include, the cost of judging a skip in any
/// context; the corpus before/after run measures it): `o3b` (read-only
/// `#ifdef OWN_X` `#include "g.h"`, then owned `w.h` includes `g.h`) and
/// `o4`, the owned feature-macro idiom (owned `#define OWN_FEATURE`,
/// read-only `#ifdef OWN_FEATURE` `#include "fmt.h"`, then an owned include
/// of `fmt.h`). And `vc1` (the guard macro defined on the command line,
/// `-DG_H` here, absent there; 0 / 1, the proof's fixture made the test's
/// in fix round 1, finding 4): not a guard skip in Kiln's record (the file
/// was never entered, so `cmdline_once_guard_skips` is 0); both skipped
/// `#ifndef G_H` groups are counted under limit (iii), as the variant
/// family's (V4) answer for a command-line macro. Mutant `OnceMarkAlways`
/// (the `Once` event marks its file whatever the influence) fails `vk3`;
/// mutant `RoGateGuard` (guard skips judged only in a read-only context)
/// passes `o3b` and `o4`, so their pins fail.
#[test]
fn wp247_once_and_guard_skip_controls() {
    let (hk, x, hm) = (WP247_HOOK, WP247_X, R180_HOOKS_MAIN);
    let accepted = |name: &str, dep: &str, extra: &[(&str, &str)], main: &str, argv: &[&[u8]]| {
        let r = r180_whole(name, dep, extra, Some(main), argv);
        assert!(!r.refused, "{name}: refused: {:?}", r.opener);
        r
    };
    let w_o = ("own/w.h", "#include \"../dep/o.h\"\n");
    let clean_o = wp247_head("1", "include \"o.h\"");
    accepted("vk1", &clean_o, &[hk, ("dep/o.h", WP247_O), w_o], WP247_WMAIN, &[]);
    let clean_g = wp247_head("1", "include \"g.h\"");
    let w_g = ("own/w.h", "#include \"../dep/g.h\"\n");
    accepted("vk2", &clean_g, &[hk, ("dep/g.h", WP247_G), w_g], WP247_WMAIN, &[]);
    accepted("vk3", WP247_TWICE, &[hk, ("dep/o.h", &wp247_once_if("1"))], hm, &[]);
    let vd3 = "#define PASS 1\n#import \"i.h\"\n#undef PASS\n#define PASS 2\n";
    let w_imp = ("own/w.h", "#import \"../dep/i.h\"\n");
    accepted("vd3", vd3, &[hk, ("dep/i.h", WP247_I), w_imp], WP247_WMAIN, &[]);
    let fmain = "#include \"own/own.h\"\nint u(acme::T* p) { return p->v; }\n";
    let argv: [&[u8]; 6] =
        [b"-include", b"own/hooks.h", b"-include", b"dep/dep.h", b"-include", b"dep/o.h"];
    accepted("ve4", &clean_o, &[hk, ("dep/o.h", WP247_O)], fmain, &argv);
    let vf3 =
        format!("{}#include \"o.h\"\n", wp247_head("__has_include(\"o.h\")", "include \"o.h\""));
    accepted("vf3", &vf3, &[hk, ("dep/o.h", WP247_O)], hm, &[]);
    let gc = ("dep/g.h", "#ifndef G_H\n#define G_H\nint dep_f(acme::T*);\n#endif\n");
    let r = accepted("vc1", "#include \"g.h\"\n#include \"g.h\"\n", &[hk, gc], hm, &[b"-DG_H"]);
    assert_eq!(r.sites, vec![("g.h".to_owned(), 1, 2, vec!["G_H".to_owned()])], "vc1: counted");
    assert_eq!(r.cmdline_skips, 0, "vc1: no guard skip in the record");
    // Named over-refusals.
    let vb2_o = "#ifndef O_H\n#define O_H\n#if OWN_X\n#pragma once\n#endif\n#ifdef SECOND\n\
                 #include \"../own/own.h\"\nint dep_f(acme::T*);\n#endif\n#define SECOND\n#endif\n";
    let r = r180_whole("vb2", WP247_TWICE, &[x, ("dep/o.h", vb2_o)], Some(hm), &[]);
    assert!(r.refused, "vb2: the named over-refusal");
    let va4 = "#if OWN_X\n#include \"mid.h\"\n#endif\n#include \"o.h\"\n";
    let extra = [x, ("dep/o.h", &wp247_once_if("1")), ("dep/mid.h", "#include \"o.h\"\n")];
    let r = r180_whole("va4", va4, &extra, Some(hm), &[]);
    assert!(r.refused, "va4: the named over-refusal");
    let w_g = ("own/w.h", "#include \"../dep/g.h\"\n");
    let o3b = "#define PASS 2\n#ifdef OWN_X\n#include \"g.h\"\n#endif\n";
    let r = r180_whole("o3b", o3b, &[x, ("dep/g.h", WP247_G), w_g], Some(WP247_WMAIN), &[]);
    assert!(r.refused, "o3b: the named over-refusal");
    assert_eq!(r.opener, Some(("w.h".to_owned(), 1)), "o3b: the owned skip");
    let fmt = "#ifndef FMT_H\n#define FMT_H\nint fmt_f(acme::T*);\n#endif\n";
    let o4 = "#include \"../own/own.h\"\n#ifdef OWN_FEATURE\n#include \"fmt.h\"\n#endif\n\
              int dep_f(acme::T*);\n";
    let feature = ("own/hooks.h", "#define OWN_FEATURE\n");
    let w_fmt = ("own/w.h", "#include \"../dep/fmt.h\"\n");
    let r = r180_whole("o4", o4, &[feature, ("dep/fmt.h", fmt), w_fmt], Some(WP247_WMAIN), &[]);
    assert!(r.refused, "o4: the named over-refusal");
    assert_eq!(r.opener, Some(("w.h".to_owned(), 1)), "o4: the owned skip");
}

/// Known limit (`docs/requests/kiln-workarounds.md` row 89, narrowed by
/// WP-247), pinned ACCEPTED: Kiln's `PpRecord::onces()` gives a
/// `_Pragma("once")` at the expansion location of its outermost invocation
/// (`kiln_pp` `pragma.rs` `pragma_once`: `sm.expansion_loc(start)`), where
/// `PpRecord::stack_events()` keeps the macro location. clang 19 0 / 1 each:
/// - `vj_once_in_macro_arg`: `ID(` `#if OWN_X` `_Pragma("once")` `#endif`
///   `)` in read-only `o.h`, included twice: the once is placed at `ID`,
///   before the `#if`, so it is not under influence, and the order check
///   of WP-180 fix round 4 (SF-D1, a directive at a macro location whose
///   invocation holds a conditional) cannot see it is at a macro location;
/// - `vh_owned_macro_once`: owned `OWN_ONCE` is `_Pragma("once")` here and
///   empty there (design 180r3's `D` the other way round), expanded in
///   read-only `o.h`: the once is not under an influenced group.
///
/// With the `_Pragma`'s own location Slip applies SF-D1 to `vj` and refuses
/// a once at a macro location in a read-only file (`vh`). This test FAILS
/// once that lands; flip both to refused (opener `dep.h:2`) and delete
/// row 89.
#[test]
fn known_limit_wp247_once_record_at_expansion_location() {
    let twice = WP247_TWICE;
    let vj = "#define ID(x) x\nID(\n#if OWN_X\n_Pragma(\"once\")\n#endif\n)\n#ifdef SECOND\n\
              #include \"../own/own.h\"\nint dep_f(acme::T*);\n#endif\n#define SECOND\n";
    let r = r180_whole("vj", twice, &[WP247_X, ("dep/o.h", vj)], Some(R180_HOOKS_MAIN), &[]);
    assert!(!r.refused, "vj: refused (Kiln's once location? flip, see the doc): {:?}", r.opener);
    let vh = "OWN_ONCE\n#ifdef SECOND\n#include \"../own/own.h\"\nint dep_f(acme::T*);\n#endif\n\
              #define SECOND\n";
    let hooks = ("own/hooks.h", "#define OWN_ONCE _Pragma(\"once\")\n");
    let r = r180_whole("vh", twice, &[hooks, ("dep/o.h", vh)], Some(R180_HOOKS_MAIN), &[]);
    assert!(!r.refused, "vh: refused (Kiln's once location? flip, see the doc): {:?}", r.opener);
}

/// Known limit, pinned ACCEPTED (WP-247 variant probe; clang 19):
/// `vg_skipped_pragma` 1 / 0 (`spec/verify.md` §2.1 limit (ii)): `o.h`'s
/// `#pragma once` under `#if !OWN_X`, skipped here, runs there, so the
/// second inclusion is entered here and skipped there. Kiln records no
/// `#pragma once` in a skipped group (as no `#line`: limit (ii)), and the
/// group holds no inclusion, so rule (2) does not judge it. P3: refused
/// (Kiln's shadow preprocess marks the file once in the shadow). (`vc3`,
/// pinned here in round 0, is counted since fix round 1:
/// [`wp247_r1_cmdline_once_guard_skips_counted`].)
#[test]
fn known_limit_wp247_skipped_pragma_once() {
    let vg = wp247_once_if("!OWN_X");
    let r = r180_whole("vg", WP247_TWICE, &[WP247_X, ("dep/o.h", &vg)], Some(R180_HOOKS_MAIN), &[]);
    assert!(!r.refused, "vg: refused (P3? flip, see the doc): {:?}", r.opener);
    assert_eq!(r.cmdline_skips, 0, "vg");
}

/// `g.h` guarded by `G_H`, defined only under `#{d}`, with `dep_f` on the
/// second entry only (review 247's `vc5` shape).
fn wp247_guard_if(d: &str) -> String {
    format!(
        "#ifndef G_H\n#{d}\n#define G_H\n#endif\n#ifdef SECOND\n#include \"../own/own.h\"\n\
         int dep_f(acme::T*);\n#endif\n#define SECOND\n#endif\n"
    )
}

/// WP-247 fix round 1, finding 1 (`spec/verify.md` §2.1 limit (iii)): a
/// guard or once skip (`SkippedGuard`, `SkippedOnce`) of a read-only file
/// whose Kiln `Inclusion::provenance` has `CMDLINE` is counted in
/// `verify.ownership.cmdline_once_guard_skips`, not refused and not
/// indeterminate (a `CMake` precompiled header is a `-include`, and would
/// make every unit indeterminate). Read from Kiln's record only: a skip
/// inherits the provenance of the guard definition or the once that marked
/// the file (Kiln WP-3963/3971). Bug class: *a once or guard skip whose
/// effect depends on command-line input is accepted without a finding*.
/// clang 19 `-E -P` count of `dep_f`, built with the flags here / without
/// them there, 0 / 1 each (`.build/impl-247/cxx/proofs_r1.txt`, generator
/// `proof_rev.py` + `cases_r1.py`); each is counted 1, the second
/// inclusion:
/// - `vc3` (review 247): `#pragma once` under `#if defined(CMD_ONCE)`,
///   `-DCMD_ONCE`;
/// - `vc5` (review 247): the guard defined under `#ifdef CMD_G`, `-DCMD_G`;
/// - `c1`: `#if CMD_LEVEL > 1`, `-DCMD_LEVEL=2` (a `-D` with a value);
/// - `c2`: the guard defined under `#if !defined(CMD_KEEP)`, `-DCMD_KEEP
///   -UCMD_KEEP` here, `-DCMD_KEEP` there (a `-U`);
/// - `c3`: `#if !defined(__STDC_HOSTED__)`, `-U__STDC_HOSTED__` (a `-U` of
///   a predefine);
/// - `c4`: `#if defined(CMD_A)` `#elif defined(CMD_B)` `#pragma once`,
///   `-DCMD_B` (an `#elif` chain);
/// - `c5`: read-only `dep.h` defines `DEP_ONCE` under `#ifdef CMD_D`, the
///   once is under `#if defined(DEP_ONCE)`, `-DCMD_D` (a derived macro);
/// - `c6`, `c7`: `-include dep/o.h` (once) or `-include dep/g.h` (guard),
///   entered first with `PASS` undefined, then skipped from `dep.h` (a
///   forced include);
/// - `c8`: `-include dep/cfg.h` defines `FORCED_ONCE`, which the once
///   reads (a forced definition).
///
/// Not counted (0 each): `c10` (a guard skip under an unrelated `-D`),
/// `c12` (an owned file's command-line once, skipped from owned code) and
/// `vk3` (a clean once). `c11` (both builds pass `-DCMD_ONCE`, 0 / 0) is
/// `vc3` to Slip, which sees one build: counted, as limit (iii) says
/// ("may"); so is `f7` (re-check 247c N3, clang 1 / 1: a forced `pch.h`
/// enters `g.h` and `#undef`s `G_H`, `dep.h` includes `g.h` twice, the
/// second skip carries `CMDLINE`). Skips made from owned code are counted
/// as any (`k1` once, `k2` guard: `dep.h` enters the file once, owned
/// `w.h` skips it, `-DCMD_ONCE` / `-DCMD_G`, clang 0 / 1; re-check 247c
/// MF). The row rule (2) refuses with is not counted again (`ve2`: the
/// forced `-include dep/o.h` line). Mutants: `IgnoreCmdlineProv` (the skip
/// rows' `CMDLINE` ignored) fails every counted case; `CountOwnedSkips`
/// (owned files counted too) fails `c12`; `CountOpener` (the refused row
/// counted too) fails `ve2`; `CountOnlyRoCtx` (skips made from read-only
/// files only) fails `k1`, `k2`.
#[test]
fn wp247_r1_cmdline_once_guard_skips_counted() {
    let (hk, hm, twice) = (WP247_HOOK, R180_HOOKS_MAIN, WP247_TWICE);
    let gtwice = "#include \"g.h\"\n#include \"g.h\"\n";
    let count = |name: &str, dep: &str, extra: &[(&str, &str)], argv: &[&[u8]]| {
        let r = r180_whole(name, dep, extra, Some(hm), argv);
        assert!(!r.refused, "{name}: refused: {:?}", r.opener);
        r.cmdline_skips
    };
    let once = |c: &str| wp247_once_if(c);
    let vc3 = once("defined(CMD_ONCE)");
    assert_eq!(count("vc3", twice, &[hk, ("dep/o.h", &vc3)], &[b"-DCMD_ONCE"]), 1, "vc3");
    let vc5 = wp247_guard_if("ifdef CMD_G");
    assert_eq!(count("vc5", gtwice, &[hk, ("dep/g.h", &vc5)], &[b"-DCMD_G"]), 1, "vc5");
    let c1 = once("CMD_LEVEL > 1");
    assert_eq!(count("c1", twice, &[hk, ("dep/o.h", &c1)], &[b"-DCMD_LEVEL=2"]), 1, "c1");
    let c2 = wp247_guard_if("if !defined(CMD_KEEP)");
    let argv: [&[u8]; 2] = [b"-DCMD_KEEP", b"-UCMD_KEEP"];
    assert_eq!(count("c2", gtwice, &[hk, ("dep/g.h", &c2)], &argv), 1, "c2");
    let c3 = once("!defined(__STDC_HOSTED__)");
    assert_eq!(count("c3", twice, &[hk, ("dep/o.h", &c3)], &[b"-U__STDC_HOSTED__"]), 1, "c3");
    let c4 = once("defined(CMD_A)\n#elif defined(CMD_B)");
    assert_eq!(count("c4", twice, &[hk, ("dep/o.h", &c4)], &[b"-DCMD_B"]), 1, "c4");
    let c5_dep = format!("#ifdef CMD_D\n#define DEP_ONCE 1\n#endif\n{twice}");
    let c5 = once("defined(DEP_ONCE)");
    assert_eq!(count("c5", &c5_dep, &[hk, ("dep/o.h", &c5)], &[b"-DCMD_D"]), 1, "c5");
    let forced: [&[u8]; 2] = [b"-include", b"dep/o.h"];
    let c6 =
        count("c6", "#define PASS 2\n#include \"o.h\"\n", &[hk, ("dep/o.h", WP247_O)], &forced);
    assert_eq!(c6, 1, "c6");
    let forced: [&[u8]; 2] = [b"-include", b"dep/g.h"];
    let c7 =
        count("c7", "#define PASS 2\n#include \"g.h\"\n", &[hk, ("dep/g.h", WP247_G)], &forced);
    assert_eq!(c7, 1, "c7");
    let c8 = once("defined(FORCED_ONCE)");
    let cfg = ("dep/cfg.h", "#define FORCED_ONCE\n");
    let forced: [&[u8]; 2] = [b"-include", b"dep/cfg.h"];
    assert_eq!(count("c8", twice, &[hk, ("dep/o.h", &c8), cfg], &forced), 1, "c8");
    // Skips made from owned code (`own/w.h`), counted (re-check 247c MF,
    // `k1`, `k2`; mutant `CountOnlyRoCtx`).
    let w_o = ("own/w.h", "#include \"../dep/o.h\"\n");
    let r = r180_whole(
        "k1",
        "#include \"o.h\"\n",
        &[hk, ("dep/o.h", &vc3), w_o],
        Some(WP247_WMAIN),
        &[b"-DCMD_ONCE"],
    );
    assert!(!r.refused && r.cmdline_skips == 1, "k1: {:?} {}", r.opener, r.cmdline_skips);
    let k2 = wp247_guard_if("if defined(CMD_G)");
    let w_g = ("own/w.h", "#include \"../dep/g.h\"\n");
    let r = r180_whole(
        "k2",
        "#include \"g.h\"\n",
        &[hk, ("dep/g.h", &k2), w_g],
        Some(WP247_WMAIN),
        &[b"-DCMD_G"],
    );
    assert!(!r.refused && r.cmdline_skips == 1, "k2: {:?} {}", r.opener, r.cmdline_skips);
    // Over-count beside `c11` (re-check 247c N3, `f7`, clang 1 / 1): forced
    // `pch.h` enters `g.h` and `#undef`s `G_H`; `dep.h` includes `g.h`
    // twice. The second is a guard skip whose definition the forced
    // `#undef` made `CMDLINE`: counted 1 though nothing differs.
    let pch = ("dep/pch.h", "#include \"g.h\"\n#undef G_H\n");
    let f7_dep = "#define PASS 2\n#include \"g.h\"\n#include \"g.h\"\n";
    let forced: [&[u8]; 2] = [b"-include", b"dep/pch.h"];
    assert_eq!(count("f7", f7_dep, &[hk, ("dep/g.h", WP247_G), pch], &forced), 1, "f7");
    // Not counted.
    let c10 = count("c10", gtwice, &[hk, ("dep/g.h", WP247_G)], &[b"-DUNRELATED"]);
    assert_eq!(c10, 0, "c10: an unrelated -D");
    let oo = once("defined(CMD_ONCE)").replace("dep_f", "own_f");
    let omain = "#include \"own/hooks.h\"\n#include \"own/own.h\"\n#include \"own/oo.h\"\n\
                 #include \"own/oo.h\"\n#include \"dep/dep.h\"\nint u(acme::T* p) { return p->v; }\n";
    let r = r180_whole("c12", "\n", &[hk, ("own/oo.h", &oo)], Some(omain), &[b"-DCMD_ONCE"]);
    assert!(!r.refused && r.cmdline_skips == 0, "c12: an owned file: {:?}", r.cmdline_skips);
    assert_eq!(count("vk3", twice, &[hk, ("dep/o.h", &once("1"))], &[]), 0, "vk3");
    // ve2: the refused row (the forced `-include dep/o.h` line) is not counted.
    let head_o = format!("{}{}", wp247_ev(), wp247_head("!M", "include \"o.h\""));
    let argv: [&[u8]; 6] =
        [b"-include", b"own/hooks.h", b"-include", b"dep/dep.h", b"-include", b"dep/o.h"];
    let fmain = "#include \"own/own.h\"\nint u(acme::T* p) { return p->v; }\n";
    let r = r180_whole("ve2c", &head_o, &[hk, ("dep/o.h", WP247_O)], Some(fmain), &argv);
    assert!(r.refused, "ve2: refused");
    assert_eq!(r.cmdline_skips, 0, "ve2: the opener is not counted again");
}

/// Known limit (iii), pinned NOT COUNTED (WP-247 fix round 1 variant
/// `c9`; clang 19 0 / 1): `o.h`'s `#pragma once` under `#if
/// defined(__OPTIMIZE__)`, built `-O2` here and without it there. Kiln's
/// provenance of the skip is `PREDEFINE`, not `CMDLINE`, and the ruling
/// counts `CMDLINE` only (a predefine is in every build; counting it would
/// count a once under `#if __cplusplus`). Neither counted nor refused, as
/// a taken predefine group is not (§2.1 limit (iii), the predefine count
/// is of skipped groups holding an inclusion).
#[test]
fn known_limit_wp247_r1_predefine_decided_once_not_counted() {
    let c9 = wp247_once_if("defined(__OPTIMIZE__)");
    let extra = [WP247_HOOK, ("dep/o.h", &c9)];
    let r = r180_whole("c9", WP247_TWICE, &extra, Some(R180_HOOKS_MAIN), &[b"-O2"]);
    assert!(!r.refused, "c9: refused: {:?}", r.opener);
    assert_eq!(r.cmdline_skips, 0, "c9: counted (PREDEFINE counted? update the doc)");
}

/// Review 247's probes of WP-247's class that Slip refuses (finding-free;
/// fix round 1 makes each a permanent test). clang 19 0 / 1 each
/// (`zz_review-247-cxx/proofs.txt` on `review-probes/247`, re-run as
/// `.build/impl-247/cxx/proofs_rev247.txt`):
/// - two spellings of one file (Kiln gives one `FileId`; an owned symlink
///   to a read-only file classifies by real path): `r1a` (`../dep/o.h`),
///   `r1b` (a symlinked file), `r1c` (the influenced entry through the
///   symlink, the owned skip through the file), `r1d` (a symlinked
///   directory), `r1e` (an owned symlink to the read-only file), `r1f` (a
///   symlinked guarded file);
/// - `r2e`: an owned `#define G_H` before the first inclusion;
/// - `#import` from a forced include after an influenced entry: `r3a`
///   (guarded), `r3b` (unguarded); `r3d`: an influenced `#import`, then a
///   skip of the same file, from a forced `dep.h`;
/// - `r4b`: the once under `#if __has_include(OWN_HDR)`;
/// - `r5`: the once in the `#else` of an owned `#if`.
///
/// Controls accepted (clang 0 / 0 or 1 / 1): `r4c` (`__has_include("o.h")`),
/// `o1` (an owned group, then an owned include), `o2` (owned code includes
/// a read-only guarded header twice). Named over-refusal (0 / 0): `r3c`, a
/// forced owned `#import` first, then a skip in `dep.h`, refused by rule
/// (2)'s owned `PASS` read (before WP-247), at `i.h:1`.
#[test]
fn wp247_r1_review_probes() {
    let (ev, hk, x, hm, wm) = (wp247_ev(), WP247_HOOK, WP247_X, R180_HOOKS_MAIN, WP247_WMAIN);
    let at = |f: &str, l: u64| Some((f.to_owned(), l));
    let refused = |name: &str,
                   dep: &str,
                   extra: &[(&str, &str)],
                   main: &str,
                   argv: &[&[u8]],
                   links: &[(&str, &str)]| {
        let r = r180_linked(name, dep, extra, Some(main), argv, links);
        assert!(r.refused, "{name}: not refused: {:?}", r.sites);
        r.opener
    };
    let oif = wp247_once_if("OWN_X");
    let o = ("dep/o.h", oif.as_str());
    let r = refused("r1a", "#include \"o.h\"\n#include \"../dep/o.h\"\n", &[x, o], hm, &[], &[]);
    assert_eq!(r, at("dep.h", 2), "r1a");
    let ln = [("dep/l.h", "o.h")];
    let r = refused("r1b", "#include \"o.h\"\n#include \"l.h\"\n", &[x, o], hm, &[], &ln);
    assert_eq!(r, at("dep.h", 2), "r1b");
    let w_o = ("own/w.h", "#include \"../dep/o.h\"\n");
    let head_l = format!("{ev}{}", wp247_head("!M", "include \"l.h\""));
    let r = refused("r1c", &head_l, &[hk, ("dep/o.h", WP247_O), w_o], wm, &[], &ln);
    assert_eq!(r, at("w.h", 1), "r1c");
    let head_o = format!("{ev}{}", wp247_head("!M", "include \"o.h\""));
    let w_sub = ("own/w.h", "#include \"../dep/sub/o.h\"\n");
    let r =
        refused("r1d", &head_o, &[hk, ("dep/o.h", WP247_O), w_sub], wm, &[], &[("dep/sub", ".")]);
    assert_eq!(r, at("w.h", 1), "r1d");
    let link_w = ("own/w.h", "#include \"lo.h\"\n");
    let lo = [("own/lo.h", "../dep/o.h")];
    let r = refused("r1e", &head_o, &[hk, ("dep/o.h", WP247_O), link_w], wm, &[], &lo);
    assert_eq!(r, at("w.h", 1), "r1e");
    let head_link_g = format!("{ev}{}", wp247_head("!M", "include \"lg.h\""));
    let w_g = ("own/w.h", "#include \"../dep/g.h\"\n");
    let lg = [("dep/lg.h", "g.h")];
    let r = refused("r1f", &head_link_g, &[hk, ("dep/g.h", WP247_G), w_g], wm, &[], &lg);
    assert_eq!(r, at("w.h", 1), "r1f");
    let g2 = ("dep/g.h", WP247_G2);
    let def_g = ("own/hooks.h", "#define G_H\n");
    let r = refused("r2e", "#define PASS 2\n#include \"g.h\"\n", &[def_g, g2], hm, &[], &[]);
    assert_eq!(r, at("g.h", 1), "r2e");
    let fmain = "#include \"own/own.h\"\nint u(acme::T* p) { return p->v; }\n";
    let pre: [&[u8]; 4] = [b"-include", b"own/hooks.h", b"-include", b"dep/dep.h"];
    let f_argv = [&pre[..], &[b"-include", b"own/f.h"]].concat();
    let head_g = format!("{ev}{}", wp247_head("!M", "include \"g.h\""));
    let imp_guarded = ("own/f.h", "#import \"../dep/g.h\"\n");
    let r = refused("r3a", &head_g, &[hk, ("dep/g.h", WP247_G), imp_guarded], fmain, &f_argv, &[]);
    assert_eq!(r, at("f.h", 1), "r3a");
    let head_i = format!("{ev}{}", wp247_head("!M", "include \"i.h\""));
    let imp_plain = ("own/f.h", "#import \"../dep/i.h\"\n");
    let r = refused("r3b", &head_i, &[hk, ("dep/i.h", WP247_I), imp_plain], fmain, &f_argv, &[]);
    assert_eq!(r, at("f.h", 1), "r3b");
    let r3d = "#define PASS 1\n#if OWN_X\n#import \"i.h\"\n#endif\n#undef PASS\n#define PASS 2\n\
               #include \"i.h\"\n";
    let r = refused("r3d", r3d, &[x, ("dep/i.h", WP247_I)], fmain, &pre, &[]);
    assert_eq!(r, at("dep.h", 7), "r3d");
    let hdr = ("own/hooks.h", "#define OWN_HDR \"o.h\"\n");
    let r4b = wp247_once_if("__has_include(OWN_HDR)");
    let r = refused("r4b", WP247_TWICE, &[hdr, ("dep/o.h", &r4b)], hm, &[], &[]);
    assert_eq!(r, at("dep.h", 2), "r4b");
    let r5 = wp247_once_if("!OWN_X\n#else");
    let r = refused("r5", WP247_TWICE, &[x, ("dep/o.h", &r5)], hm, &[], &[]);
    assert_eq!(r, at("dep.h", 2), "r5");
    // Controls.
    let accepted = |name: &str, dep: &str, extra: &[(&str, &str)], main: &str| {
        let r = r180_whole(name, dep, extra, Some(main), &[]);
        assert!(!r.refused, "{name}: refused: {:?}", r.opener);
    };
    let r4c = wp247_once_if("__has_include(\"o.h\")");
    accepted("r4c", WP247_TWICE, &[hk, ("dep/o.h", &r4c)], hm);
    let w1 = ("own/w.h", "#if OWN_X\n#include \"../dep/g.h\"\n#endif\n#include \"../dep/g.h\"\n");
    accepted("o1", "#define PASS 2\n", &[x, ("dep/g.h", WP247_G), w1], wm);
    let w2 = ("own/w.h", "#include \"../dep/g.h\"\n#include \"../dep/g.h\"\n");
    accepted("o2", "#define PASS 2\n", &[hk, ("dep/g.h", WP247_G), w2], wm);
    // Named over-refusal (before WP-247).
    let argv: [&[u8]; 6] =
        [b"-include", b"own/hooks.h", b"-include", b"own/f.h", b"-include", b"dep/dep.h"];
    let f3c = ("own/f.h", "#define PASS 1\n#import \"../dep/i.h\"\n#undef PASS\n");
    let r3c = "#define PASS 2\n#if !M\n#include \"i.h\"\n#endif\n";
    let r = refused("r3c", r3c, &[hk, ("dep/i.h", WP247_I), f3c], fmain, &argv, &[]);
    assert_eq!(r, at("i.h", 1), "r3c");
}

/// `g.h` guarded by `G_H`, declaring `dep_f` when `PASS` is defined.
const WP247_G2: &str = "#ifndef G_H\n#define G_H\n#ifdef PASS\n#include \"../own/own.h\"\n\
                        int dep_f(acme::T*);\n#endif\n#endif\n";

/// Known limit (iv) (`spec/verify.md` §2.1, §9.2 (c)), pinned ACCEPTED
/// (review 247 finding 5): an owned `#undef` of a read-only guard. clang 19
/// 1 / 0 each: the file is re-entered here and skipped there, so `dep_f`
/// is here only (more read-only text here, not less: the "taken as
/// present wherever made" direction of (iv), as `r2f`).
/// - `r2a`: read-only `dep.h` includes `g.h`, then owned `u.h` (`#undef
///   G_H`), then `#define PASS 2` and `g.h` again;
/// - `r2d`: the same with the `#undef` under owned `#if OWN_X`;
/// - `r2c`: `dep.h` includes `g.h`; owned `w.h` undefines `G_H` and
///   includes `g.h` (an owned inclusion);
/// - `r2f`: a taken read-only `#ifdef OWN_X` declaring `dep_f`;
/// - `f1` (re-check 247c N2): a read-only forced include (`-include
///   dep/pch.h`) enters `g.h` and `#undef`s `G_H`; `dep.h` includes `g.h`
///   once (the same direction, made by read-only command-line input).
///
/// Control (0 / 1, outside the variant model): `r2b`, `u.h` empty here and
/// `#undef G_H` there: V1, the dependency's build has no owned directive.
/// A refusal of `r2a` would need V2 to vary owned `#undef`s of read-only
/// guards; the flip is the corpus's call (P3).
#[test]
fn known_limit_wp247_r1_owned_undef_of_read_only_guard() {
    let (hk, x, hm) = (WP247_HOOK, WP247_X, R180_HOOKS_MAIN);
    let g2 = ("dep/g.h", WP247_G2);
    let u = "#include \"g.h\"\n#include \"../own/u.h\"\n#define PASS 2\n#include \"g.h\"\n";
    let accepted = |name: &str, dep: &str, extra: &[(&str, &str)], main: &str| {
        let r = r180_whole(name, dep, extra, Some(main), &[]);
        assert!(!r.refused, "{name}: refused (V2 varies owned #undef? flip): {:?}", r.opener);
    };
    accepted("r2a", u, &[hk, g2, ("own/u.h", "#undef G_H\n")], hm);
    accepted("r2d", u, &[x, g2, ("own/u.h", "#if OWN_X\n#undef G_H\n#endif\n")], hm);
    let w = ("own/w.h", "#undef G_H\n#include \"../dep/g.h\"\n");
    accepted("r2c", "#include \"g.h\"\n#define PASS 2\n", &[hk, g2, w], WP247_WMAIN);
    let r2f = "#ifdef OWN_X\n#include \"../own/own.h\"\nint dep_f(acme::T*);\n#endif\n";
    accepted("r2f", r2f, &[x], hm);
    accepted("r2b", u, &[hk, g2, ("own/u.h", "")], hm);
    // f1 (re-check 247c N2): a read-only forced include `#undef`s the
    // guard: `-include dep/pch.h`, `pch.h` includes `g.h` then `#undef
    // G_H`; `dep.h` includes `g.h` once (re-entered here, skipped there).
    let gs = "#ifndef G_H\n#define G_H\n#ifdef SECOND\n#include \"../own/own.h\"\n\
              int dep_f(acme::T*);\n#endif\n#define SECOND\n#endif\n";
    let pch = ("dep/pch.h", "#include \"g.h\"\n#undef G_H\n");
    let forced: [&[u8]; 2] = [b"-include", b"dep/pch.h"];
    let r = r180_whole("f1", "#include \"g.h\"\n", &[hk, ("dep/g.h", gs), pch], Some(hm), &forced);
    assert!(!r.refused, "f1: refused (V2 varies forced #undef? flip): {:?}", r.opener);
    assert_eq!(r.cmdline_skips, 0, "f1: no skip");
}

/// Outside V1, pinned ACCEPTED (review 247 finding 6; `spec/verify.md`
/// §2.1 the variant family): `__has_include` of a literal owned path. The
/// model does not vary the file set, so the owned file is present in both
/// builds. clang 19 0 / 1 each, with the owned file absent there:
/// - `r4a`: the once under `#if __has_include("../own/flag.h")`;
/// - `r4d`: under `#if __has_include(<own_flag.h>)`, found through `-Iown`.
///
/// (`r4b`, the path named by an owned macro, is refused:
/// [`wp247_r1_review_probes`].)
#[test]
fn known_limit_wp247_r1_has_include_of_a_literal_owned_path() {
    let (hk, hm) = (WP247_HOOK, R180_HOOKS_MAIN);
    let r4a = wp247_once_if("__has_include(\"../own/flag.h\")");
    let r =
        r180_whole("r4a", WP247_TWICE, &[hk, ("dep/o.h", &r4a), ("own/flag.h", "")], Some(hm), &[]);
    assert!(!r.refused, "r4a: refused (the file set varied? flip): {:?}", r.opener);
    let r4d = wp247_once_if("__has_include(<own_flag.h>)");
    let extra = [hk, ("dep/o.h", &r4d), ("own/own_flag.h", "")];
    let r = r180_whole("r4d", WP247_TWICE, &extra, Some(hm), &[b"-Iown"]);
    assert!(!r.refused, "r4d: refused (the file set varied? flip): {:?}", r.opener);
}

/// Pinned (review 247 finding 6, `r3e`): `-imacros` makes the unit fail
/// before the walk, so it fails closed (no output). Not a Kiln defect:
/// Kiln's driver reads `-imacros` since Kiln WP-2822; Slip refuses the
/// flag itself (`slip_kiln::check::not_modelled`, WP-163: the lookup
/// guards do not know the file it reads; `Rejection::UnsupportedFlag`).
/// clang 19 0 / 0: `-imacros dep/o.h` (a once file) and `dep.h` including
/// `o.h` with `PASS` 2. When Slip models `-imacros` (Kiln WP-3971 gives
/// its directives `CMDLINE` provenance) this test FAILS; then assert the
/// unit accepted, and the skip of `o.h` counted under limit (iii).
#[test]
fn known_limit_wp247_r1_imacros_not_modelled() {
    let files = [
        ("own/own.h", R180_OWN),
        ("own/hooks.h", "#define OWN_HOOK\n"),
        ("dep/dep.h", "#define PASS 2\n#include \"o.h\"\n"),
        ("dep/o.h", WP247_O),
        ("main.cpp", R180_HOOKS_MAIN),
    ];
    let root = wp180_disk_case("wp180r-r3e", &files);
    let (shard, out, _) =
        wp180_disk_shard_edited(&root, "main.cpp", &[b"-imacros", b"dep/o.h"], &[], |_, _| {});
    let o = &shard.outcome;
    assert_eq!(o.status, slip_model::Status::Rejected, "r3e: Slip models -imacros? flip: {o:?}");
    assert!(o.message.contains("-imacros"), "r3e: the rejection names the flag: {o:?}");
    assert!(out.is_none(), "r3e: no digest of a rejected unit");
}

/// Re-check b of the P1c fix round, MF `OnceOwned` (pinned ACCEPTED): an
/// owned `#pragma once` header that read-only text skips is not G4's, as
/// an owned guarded one is not (`g4own-ctl`). `once_own_ctl`: read-only
/// `dep.h` includes owned `own/oo.h` under the influenced `#if OWN_X`, then
/// again, skipped as once-included. `once_own_unord_ctl`: the same skip in
/// a stream the walk cannot order (as `k_r4_once`). clang 19 0 / 0 each
/// (`.build/impl-180-p1c/close/cxx/`; `OWN_X` 0 there). P3: the same.
/// Mutant `OnceOwned` (the once rule and the entry mark take owned files).
#[test]
fn wp180r3_once_skip_of_owned_header_not_g4() {
    let oo = ("own/oo.h", "#pragma once\nnamespace oo {}\n");
    let x = ("own/hooks.h", "#define OWN_X 1\n");
    let twice = "#include \"../own/oo.h\"\n#ifdef NOPE\n";
    let head = format!("#if OWN_X\n#include \"../own/oo.h\"\n#endif\n{twice}");
    let r = r180_case("once_own_ctl", &head, &[x, oo], Some(R180_HOOKS_MAIN), &[]);
    assert!(!r.refused, "once_own_ctl: {:?}", r.sites);
    let unord = format!(
        "#define A 1\n#define ID(x) x\nID(\n#ifdef A\n_Pragma(\"push_macro(\\\"Q\\\")\")\n#endif\n)\n\
         #include \"../own/oo.h\"\n{twice}"
    );
    let r = r180_case("once_own_unord_ctl", &unord, &[oo], None, &[]);
    assert!(!r.refused, "once_own_unord_ctl: {:?}", r.sites);
}

/// Re-check b of the P1c fix round, MF `StateAnyDef` (pinned ACCEPTED): a
/// user `#define __LINE__ 7` (clang 19 warns, `-Wbuiltin-macro-redefined`,
/// and takes it) in read-only `dep.h`, after an owned `#line OWN_LN`, read
/// in the judged `#if __LINE__ < 5`: the read is of the read-only user
/// definition, not of Kiln's builtin (`DefSource::Builtin`), so it is not
/// a G2 state read. clang 19 0 / 0 (`state_user_line_ctl`,
/// `.build/impl-180-p1c/close/cxx/`; `OWN_LN` 100 here, 2 there); without
/// the shadowing definition the same read is refused (`i07b`, 0 / 1). P3:
/// the same. Mutant `StateAnyDef` (`is_state_def` ignores the source).
#[test]
fn wp180r3_user_define_of_state_name_not_state_read() {
    let ln = [("own/hooks.h", "#define OWN_LN 100\n")];
    let head = "#line OWN_LN\n#define __LINE__ 7\n#if __LINE__ < 5\n";
    r3_accepted("state_user_line_ctl", head, &ln, Some(R180_HOOKS_MAIN));
}

/// `spec/verify.md` §2.1 limit (iii) (L7), pinned ACCEPTED (limit (ii)):
/// a group rule (2) does not judge (no inclusion in it) whose condition
/// reads an evented name, and whose content (a `#define`, a guard
/// `#undef`, a header-name `#define`) decides a later judged condition.
/// Kiln records no directive in a skipped group, so nothing reaches the
/// judged one. Review P1c (round 1) `l7_define`, `l7_guard`, `l7_hasinc`,
/// `l7_nested`: clang 19 0 / 1 each (`.build/review-180-p1c/cxx/`;
/// `OWN_HOOK` pops `M` there); accepted before and after design 180r3.
/// P3: refused (K3).
#[test]
fn wp180r3_l7_unjudged_evented_groups_limit_ii() {
    let p = r180_push("M");
    let hm = Some(R180_HOOKS_MAIN);
    let hk = ("own/hooks.h", "#define OWN_HOOK\n");
    let l7 = format!("#define M 0\n{p}#undef M\n#define M 1\nOWN_HOOK\n");
    let define = format!("{l7}#if !M\n#define FEATURE 1\n#endif\n#if FEATURE\n");
    r3_accepted("l7_define", &define, &[hk], hm);
    let gp = "#ifndef DEP_G\n#define DEP_G\n#if PASS == 2\n#include \"../own/own.h\"\n\
              int dep_f(acme::T*);\n#endif\n#endif\n";
    let guard = format!(
        "#define PASS 1\n#include \"g.h\"\n#undef PASS\n#define PASS 2\n{l7}#if !M\n#undef DEP_G\n\
         #endif\n#include \"g.h\"\n"
    );
    let r = r180_whole("l7_guard", &guard, &[hk, ("dep/g.h", gp)], hm, &[]);
    assert!(!r.refused, "l7_guard: refused: {:?}", r.sites);
    let hasinc = format!(
        "{l7}#if !M\n#define HDR \"b.h\"\n#endif\n#ifndef HDR\n#define HDR \"nonexist.h\"\n#endif\n\
         #if __has_include(HDR)\n"
    );
    r3_accepted("l7_hasinc", &hasinc, &[hk, ("dep/b.h", "")], hm);
    let nested = format!("{l7}#ifdef M\n#if !M\n#define FEATURE 1\n#endif\n#endif\n#if FEATURE\n");
    r3_accepted("l7_nested", &nested, &[hk], hm);
}

/// Review P1c findings R2, R3, R4: the cases that kill the surviving
/// mutants. `k_r2` pins an over-refusal (clang 0 / 0): a `__COUNTER__` read
/// in an owned header's own non-MI guard, skipped on its second entry
/// through read-only `dep.h`; the G2 hit is not exempt for the condition's
/// own file (mutant R2). `k_r3_once`, `k_r3_guard`: a computed inclusion in
/// a read-only context whose row is a once or guard skip, refused by G3
/// whatever the outcome (mutant R3). `k_r4`: an unordered stream (a
/// `_Pragma` under a conditional in a macro argument) disturbs every guard,
/// so a clean guard skip refuses (mutant R4), and so does a clean once skip
/// (`k_r4_once`, mutant R4-once); `k_r4_ctl`, the same without the
/// unordered stream, accepted. Confirmed conservative choices
/// (coordinator, P1c review). P3: per Kiln's shadow.
#[test]
fn wp180r3_mutant_killers_r2_r3_r4() {
    let g = "#if __COUNTER__ < 1 && !defined(OWN_G)\n#define OWN_G 1\n\
             namespace acme { struct G { int v; }; }\n#endif\n";
    let main = "#include \"own/g.h\"\n#include \"dep/dep.h\"\nint u(acme::G* p) { return p->v; }\n";
    let tail = "#include \"../own/g.h\"\nnamespace dep_ns { void k(); }\n";
    let r = r180_whole("k_r2", tail, &[("own/g.h", g)], Some(main), &[]);
    assert!(r.refused, "k_r2: not refused: {:?}", r.sites);
    let hm = Some(R180_HOOKS_MAIN);
    let head = "#include \"a.h\"\n#include OWN_HDR\n#if FEATURE\n";
    let hooks = ("own/hooks.h", "#define OWN_HDR \"a.h\"\n");
    let b2 = ("dep/b2.h", "#define FEATURE 1\n");
    let r = r3_refused("k_r3_once", head, &[hooks, ("dep/a.h", "#pragma once\n"), b2], hm);
    assert_eq!(r.opener, Some(("dep.h".to_owned(), 2)), "k_r3_once names the directive");
    let a_g = ("dep/a.h", "#ifndef A_H\n#define A_H\n#endif\n");
    let r = r3_refused("k_r3_guard", head, &[hooks, a_g, b2], hm);
    assert_eq!(r.opener, Some(("dep.h".to_owned(), 2)), "k_r3_guard names the directive");
    let dep = "#define A 1\n#define ID(x) x\nID(\n#ifdef A\n_Pragma(\"push_macro(\\\"Q\\\")\")\n#endif\n)\n\
               #include \"g.h\"\n#include \"g.h\"\n#ifdef Q\n#endif\nnamespace dep_ns { void k(); }\n";
    let gh = ("dep/g.h", "#ifndef G_H\n#define G_H\n#endif\n");
    let r = r180_whole("k_r4", dep, &[gh], None, &[]);
    assert!(r.refused, "k_r4: not refused: {:?}", r.sites);
    // k_r4_once (P1c fix round): the same with a `#pragma once` header.
    let r = r180_whole("k_r4_once", dep, &[("dep/g.h", "#pragma once\n")], None, &[]);
    assert!(r.refused, "k_r4_once: not refused: {:?}", r.sites);
    let ctl =
        "#include \"g.h\"\n#include \"g.h\"\n#ifdef Q\n#endif\nnamespace dep_ns { void k(); }\n";
    let r = r180_whole("k_r4_ctl", ctl, &[gh], None, &[]);
    assert!(!r.refused, "k_r4_ctl: {:?}", r.sites);
}

/// Design 180r3 G1 (`spec/verify.md` §2.1 rule (2) (d)): a read of an
/// evented name is not exempt for the condition's own file. `own/g.h` has a
/// non-MI guard (`#if !defined(OWN_G) && !defined(OWN_ALT)`); its second
/// entry, through read-only `dep.h`, is skipped reading its own `OWN_G`
/// (`reads_earlier_self`, so the file's own definitions are exempt). With a
/// `push_macro`/`pop_macro` of `OWN_G` in the unit the read is a hit all the
/// same: refused (`eg1`). Without it the exemption holds: accepted
/// (`eg1-ctl`, as fixture `skipped-non-mi-guard`). clang 0 / 0 for both
/// (`t/eg1`: a named over-refusal of §2.4's first class). P3: refused per
/// Kiln's shadow. Mutant U5.
#[test]
fn wp180r3_evented_name_not_exempt_for_own_file() {
    let g = "#if !defined(OWN_G) && !defined(OWN_ALT)\n#define OWN_G 1\n\
             namespace acme { struct G { int v; }; }\n#endif\n";
    let main = "#include \"own/g.h\"\n#include \"dep/dep.h\"\nint u(acme::G* p) { return p->v; }\n";
    let tail = "#include \"../own/g.h\"\nnamespace dep_ns { void k(); }\n";
    let dep = format!("{}{}{tail}", r180_push("OWN_G"), r180_pop("OWN_G"));
    let r = r180_whole("eg1", &dep, &[("own/g.h", g)], Some(main), &[]);
    assert!(r.refused, "eg1: an evented read is not exempt for its own file: {:?}", r.sites);
    let r = r180_whole("eg1-ctl", tail, &[("own/g.h", g)], Some(main), &[]);
    assert!(!r.refused, "eg1-ctl: the own-file exemption holds: {:?}", r.sites);
}

/// `spec/verify.md` §2.1 rule (2) (c), kept by design 180r3: a name an
/// owned `#undef` cleared (ending a read-only definition) is a hit when a
/// judged condition reads it undefined (`c2r`: clang 0 / 1, `t/c2r`), and a
/// clean `#define` re-establishes it: after a clean `#define` and a clean
/// `#undef` the same read is no hit (`c2`: clang 0 / 0, `t/c2`). P3: the same.
/// Mutant Pc2 (a clean `#define` does not reset `cleared`).
#[test]
fn wp180r3_clean_define_resets_cleared() {
    let u = [("own/u.h", "#undef X\n")];
    let c2r = "#define X 1\n#include \"../own/u.h\"\n#ifdef X\n";
    let r = r3_refused("c2r", c2r, &u, None);
    assert!(r.sites.is_empty(), "c2r: {:?}", r.sites);
    let c2 = "#define X 1\n#include \"../own/u.h\"\n#define X 2\n#undef X\n#ifdef X\n";
    r3_accepted("c2", c2, &u, None);
}

/// Design 180r3 §2.3 `A2`: `#if OWN_P` with `OWN_P` function-like here:
/// Kiln records a `Left` read with the owned definition, so rule (2)
/// refuses it as on main. clang 0 / 1 (`OWN_P=1`). P3: refused.
#[test]
fn wp180r3_function_like_left_in_condition_refused() {
    r3_refused("A2", "#if OWN_P\n", &[("own/hooks.h", R3_FL)], Some(R180_HOOKS_MAIN));
}

/// Design 180r3 §2.4, named over-refusals until P3 (same answer in both
/// builds, or a command-line difference that was to be counted): `i15`
/// (clang 0 / 0; P3 not refused), `k1`–`k4` (clang 0 / 1 by the command
/// line; P3 counted `[PROLOGUE]`, `[ID]`, `[S]`, `[A]`). Pinned elsewhere:
/// `r03`, `o2` (`wp180r_rule2_influenced_pair_and_mixed_bracket_refused`),
/// `h01`–`h03b`, `g06a`, `g06c` (`wp180r_limit_iii_stack_provenance_by_matched_push`),
/// `h07`, `h08` (`wp180_limit_iii_named_bounds_line_counter_balanced_shift`),
/// `c3` (`wp180r_rule2_counter_after_owned_expansion_refused`), `a1`
/// (`wp180_limit_iii_pragma_operator_shift_from_cmdline_macro`), the `w01f`
/// control (fixture `skipped-w01f-pragma-push-in-macro-arg-control`).
#[test]
fn wp180r3_interim_over_refusals() {
    let (p, q) = (r180_push("M"), r180_pop("M"));
    let check = |name: &str, head: &str, argv: &[&[u8]]| {
        let r = r180_case(name, head, &[], None, argv);
        assert!(r.refused, "{name}: not refused");
        assert!(r.sites.iter().all(|s| s.1 != r180_line(head)), "{name}: {:?}", r.sites);
    };
    let i15 = format!(
        "#define DO_PRAGMA(x) _Pragma(#x)\n#define M 1\n{p}#define M 2\nDO_PRAGMA(push_macro(\"M\"))\n\
         #define M 3\n{q}{q}#if M != 1\n"
    );
    check("i15", &i15, &[]);
    let k1 = format!("#define M 0\n{p}#define M 1\n{p}PROLOGUE\n{q}{q}#if M\n");
    check("k1", &k1, &[b"-DPROLOGUE="]);
    check("k2", "enum { e = ID };\n#if __COUNTER__ == 1\n", &[b"-DID=0"]);
    let k3 =
        format!("#define M 1\n{p}#define M 2\n#pragma push_macro(S)\n#define M 3\n{q}#if M == 2\n");
    check("k3", &k3, &[b"-DS=\"X\""]);
    let k4 = format!(
        "#define CAT(a,b) a##b\n#define XCAT(a,b) CAT(a,b)\n\
         #define PUSH_IF_1 _Pragma(\"push_macro(\\\"M\\\")\")\n#define PUSH_IF_0\n#define M 0\n{p}\
         #define M 1\n{p}XCAT(PUSH_IF_, A)\n{q}{q}#if M\n"
    );
    check("k4", &k4, &[b"-DA=0"]);
}

/// Design 180r3 §2.5, known wrong answers accepted under F1 (`spec/verify.md`
/// §2.1 limit (vi)): `j1` (push and pop both hidden in owned macros; clang
/// 0 / 1, `t/j1n`), `J1B` (an owned stack operand naming a macro with no
/// other stack event; clang 0 / 1, `OWN_S="M"`), `D` (a hidden
/// `_Pragma("once")` in a read-only file included twice; clang 0 / 1).
/// P3: `j1`, `J1B` per Kiln's mode, `D` per KQ-D.
#[test]
fn wp180r3_f1_residuals_accepted() {
    let hm = Some(R180_HOOKS_MAIN);
    let j1 = "#define M 0\nOWN_PUSH\n#undef M\n#define M 1\nOWN_POP\n#if !M\n";
    r3_accepted("j1", j1, &[("own/hooks.h", "#define OWN_PUSH\n#define OWN_POP\n")], hm);
    let j1b = "#define M 0\n#pragma push_macro(OWN_S)\n#undef M\n#define M 1\n\
               #pragma pop_macro(OWN_S)\n#if !M\n";
    r3_accepted("J1B", j1b, &[("own/hooks.h", "#define OWN_S \"X\"\n")], hm);
    let twice = "OWN_HOOK\n#ifndef SEEN\n#define SEEN 1\n#else\n#define SECOND 1\n#endif\n";
    let d = "#include \"twice.h\"\n#include \"twice.h\"\n#ifndef SECOND\n";
    r3_accepted("D", d, &[("own/hooks.h", "#define OWN_HOOK\n"), ("dep/twice.h", twice)], hm);
}

/// `spec/verify.md` §2.1 limit (ii), unchanged by design 180r3: a skipped
/// group holding a `#define` or a `push_macro` with no visible stack event
/// in the unit (Kiln records nothing in a skipped group) controlling a later
/// skip is accepted. clang 0 / 1 each (`OWN_X=0`; `t/lim2a`, `t/lim2b`). P3:
/// refused (K3).
#[test]
fn wp180r3_skipped_group_limit_ii() {
    let hm = Some(R180_HOOKS_MAIN);
    let x = [("own/hooks.h", "#define OWN_X 1\n")];
    let p = r180_push("M");
    r3_accepted(
        "lim2a",
        &format!("#define M 0\n#if !OWN_X\n{p}#undef M\n#define M 1\n#endif\n#if M\n"),
        &x,
        hm,
    );
    r3_accepted("lim2b", "#define M 0\n#if !OWN_X\n#undef M\n#define M 1\n#endif\n#if M\n", &x, hm);
}

/// Review i `i16`: `__pragma(push_macro("M"))` (`-fms-extensions`) in an
/// owned macro used in read-only text. clang 0 / 1. The front end fails the
/// unit, so nothing is accepted. P3: the same.
#[test]
fn wp180r2_ms_pragma_fails_closed() {
    let (p, q) = (r180_push("M"), r180_pop("M"));
    let dep = format!("#define M 1\n{p}#define M 0\n{p}OWN_PROLOGUE\n{q}{q}#if M\n{R180_TAIL}");
    let root = wp180_disk_case(
        "wp180r3-i16",
        &[
            ("own/own.h", R180_OWN),
            ("own/hooks.h", "#define OWN_PROLOGUE __pragma(push_macro(\"M\"))\n"),
            ("dep/dep.h", &dep),
            ("main.cpp", R180_HOOKS_MAIN),
        ],
    );
    let (out, _) = wp180_disk_try(&root, "main.cpp", &[b"-fms-extensions"], |_| {});
    assert!(out.is_none(), "i16: the unit must fail: {out:?}");
}
