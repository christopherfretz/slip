//! WP-285: the stringized-argument rule (G-str) for any claimed edit
//! (`spec/verify.md` §4 step 2r, §4.4, §7.4; design
//! `verify-general-acceptance.md` §4). Every image here is a `slip rename`
//! of `f` to `renamed` (no namespace rule) over `gstr-any/<probe>/pre/`.
//!
//! A right twin is the rename's own edit set: its observer is accepted by
//! outcome with the reason `strings_changed`, never strictly, and the run
//! lists the changed string. A wrong image is either the rename's own set
//! (when the rename itself must not be accepted) or that set changed by
//! hand and given to `slip check`: it is `not_verified`, its holder
//! `changed`.

use std::path::PathBuf;

use slip_model::edits::{Piece, tiers};
use slip_model::editset::{Edit, EditSet};

use super::{Out, case_scratch::Scratch, common, parse_fixture, path_str, slip};

const CHECK: &str = "gstr-any/check";
const QUALIFIED: &str = "gstr-any/qualified";
const NEVER_SUBSTITUTED: &str = "gstr-any/never-substituted";
const BOUND_SIZEOF: &str = "gstr-any/bound-sizeof";
const BOUND_TEMPLATE: &str = "gstr-any/bound-template";
const BOUND_AUTO_REF: &str = "gstr-any/bound-auto-ref";
const OTHER_ENTITY: &str = "gstr-any/other-entity";
const VIABILITY: &str = "gstr-any/viability";
const SET_SITE: &str = "gstr-any/set-site";
const REG_LOOKUP: &str = "gstr-any/reg-lookup";
const CONCAT: &str = "gstr-any/concat";
const NESTED: &str = "gstr-any/nested";
const NESTED_BODY: &str = "gstr-any/nested-body";
const ATTEMPT_KEPT: &str = "gstr-any/attempt-kept";

pub(super) const FIXTURES: &[&str] = &[
    CHECK,
    QUALIFIED,
    NEVER_SUBSTITUTED,
    BOUND_SIZEOF,
    BOUND_TEMPLATE,
    BOUND_AUTO_REF,
    OTHER_ENTITY,
    VIABILITY,
    SET_SITE,
    REG_LOOKUP,
    CONCAT,
    NESTED,
    NESTED_BODY,
    ATTEMPT_KEPT,
];

/// One rename of a fixture: its work directory, `pre/`, the plan, and what
/// `slip rename` printed.
struct Renamed {
    rel: &'static str,
    work: Scratch,
    pre: PathBuf,
    plan: String,
    out: Out,
}

/// `slip rename --from f --to renamed` over the fixture `rel`, owning
/// its `pre/`, without writing.
fn rename(rel: &'static str, tag: &str) -> Renamed {
    rename_with(rel, tag, &[])
}

/// [`rename`] with the further arguments `extra`.
fn rename_with(rel: &'static str, tag: &str, extra: &[&str]) -> Renamed {
    let work =
        Scratch::from_root(common::work_root, &format!("wp285-{}-{tag}", rel.replace('/', "__")))
            .unwrap();
    let (pre, plan) = parse_fixture(rel, &work);
    let out = slip(
        &work,
        &[
            "rename",
            "--plan",
            &plan,
            "--from",
            "f",
            "--to",
            "renamed",
            "--owned",
            path_str(&pre),
            "--store",
            "store",
            "-j",
            "1",
        ]
        .into_iter()
        .chain(extra.iter().copied())
        .collect::<Vec<_>>(),
    );
    Renamed { rel, work, pre, plan, out }
}

impl Renamed {
    fn shown(&self, out: &Out) -> String {
        format!("{}: {:?}\n{}\n{}", self.rel, out.code(), out.stdout, out.stderr)
    }

    /// The rename's edit set.
    fn set(&self) -> EditSet {
        let id = self
            .out
            .value("edits")
            .unwrap_or_else(|| panic!("no `edits` line: {}", self.shown(&self.out)))
            .split(':')
            .next()
            .unwrap()
            .trim()
            .to_owned();
        let bytes = std::fs::read(self.work.join("store").join("edits").join(format!("{id}.edts")))
            .unwrap_or_else(|e| panic!("{}: the set: {e}", self.rel));
        EditSet::from_bytes(&bytes).expect("an edit set")
    }

    /// `slip check` of round 1 with `set`.
    fn check(&self, set: &EditSet) -> Out {
        set.validate().unwrap_or_else(|e| panic!("{}: the set is invalid: {e}", self.rel));
        std::fs::write(self.work.join("image.edts"), set.to_bytes()).expect("image.edts");
        slip(
            &self.work,
            &[
                "check",
                "--plan",
                &self.plan,
                "--round",
                "1",
                "--edits",
                "image.edts",
                "--store",
                "store",
                "-j",
                "1",
            ],
        )
    }

    /// The byte range of the `occ`-th `needle` in `pre/m.cpp`, and the
    /// index of that file in `set`.
    fn at(&self, set: &EditSet, needle: &str, occ: usize) -> (u64, u64, u64) {
        let path = self.pre.join("m.cpp");
        let text = std::fs::read_to_string(&path).expect("m.cpp");
        let (lo, _) = text
            .match_indices(needle)
            .nth(occ)
            .unwrap_or_else(|| panic!("{}: no {occ}-th `{needle}`", self.rel));
        let file = set.file_index(path_str(&path).as_bytes()).expect("m.cpp is in the set");
        (file, lo as u64, (lo + needle.len()) as u64)
    }
}

fn line<'a>(out: &'a Out, prefix: &str) -> Option<&'a str> {
    out.stdout.lines().find(|l| l.starts_with(prefix))
}

/// The run is accepted by outcome (never strictly) and lists `strings`
/// changed string literals of `holder`.
fn assert_by_outcome(r: &Renamed, out: &Out, holder: &str, strings: u64) {
    let shown = r.shown(out);
    assert_eq!(out.code(), Some(0), "{shown}");
    assert!(out.stdout.lines().any(|l| l == "state verified_by_outcome"), "{shown}");
    assert!(line(out, "tier ").is_some_and(|l| l.starts_with("tier by_outcome: ")), "{shown}");
    let note = format!(
        "note: stringised argument changed {} {holder} ({strings})",
        path_str(&r.pre.join("m.cpp"))
    );
    assert!(out.stdout.lines().any(|l| l == note), "{note}: {shown}");
    assert!(!out.stdout.lines().any(|l| l.starts_with("finding ")), "{shown}");
}

/// The run is not accepted: `not_verified`, `tier not_accepted`, exit 1,
/// and a finding of `kind` on `holder`.
fn assert_refused(r: &Renamed, out: &Out, kind: &str, holder: &str) {
    let shown = r.shown(out);
    assert_eq!(out.code(), Some(1), "{shown}");
    assert!(out.stdout.lines().any(|l| l == "state not_verified"), "{shown}");
    assert!(line(out, "tier ").is_some_and(|l| l.starts_with("tier not_accepted: ")), "{shown}");
    let finding = format!("finding {kind} {holder}: ");
    assert!(out.stdout.lines().any(|l| l.starts_with(&finding)), "{finding}: {shown}");
    assert!(!out.stdout.lines().any(|l| l.starts_with("note: stringised argument")), "{shown}");
}

/// An edit of `set` at `(file, lo, hi)` to `pieces`, replacing the edit at
/// that place if the set has one; the edits stay in order.
fn put(set: &mut EditSet, (file, lo, hi): (u64, u64, u64), pieces: Vec<Piece>) {
    let mut edit = set.edits.first().cloned().expect("the rename edits");
    set.edits.retain(|e| e.file != file || e.hi <= lo || e.lo >= hi);
    edit.file = file;
    edit.lo = lo;
    edit.hi = hi;
    edit.pieces = pieces;
    edit.tiers = tiers::T0;
    edit.macro_site = None;
    set.edits.push(edit);
    set.edits.sort_by_key(|e: &Edit| (e.file, e.lo));
}

/// The key the rename's spelled pieces mean.
fn renamed_key(set: &EditSet) -> slip_model::edits::KeyId {
    set.edits
        .iter()
        .flat_map(|e| &e.pieces)
        .find_map(|p| match p {
            Piece::Spelled { key, .. } => Some(*key),
            _ => None,
        })
        .expect("a spelled piece")
}

/// The key of the subject a refused set's first refusal names.
fn refused_key(set: &EditSet) -> slip_model::edits::KeyId {
    set.refusals.iter().find_map(|r| r.subject).expect("a refusal of the subject")
}

fn spelled(set: &EditSet, text: &str) -> Piece {
    Piece::Spelled { key: renamed_key(set), text: text.as_bytes().to_vec() }
}

fn literal(text: &str) -> Piece {
    Piece::Literal(text.as_bytes().to_vec())
}

// ----- right twins and C3 -----------------------------------------------------------------

/// The right twin of the `check` images: `CHECK(f(k)==3)` renamed. The
/// observer is accepted by outcome with `strings_changed`; `slip check` of
/// the same set says the same.
#[test]
fn wp285_check_right_is_by_outcome() {
    let r = rename(CHECK, "right");
    assert_by_outcome(&r, &r.out, "t()", 1);
    assert!(!r.out.stdout.contains("qualified name refused"), "{}", r.shown(&r.out));
    let checked = r.check(&r.set());
    assert_by_outcome(&r, &checked, "t()", 1);
}

/// C3: the stringized name is read at run time (`lookup("f")` finds what
/// `REG(f)` registered), which no comparison sees. The rename is accepted
/// by outcome, never strictly, and the changed string is listed.
#[test]
fn wp285_reg_lookup_is_by_outcome_and_lists_the_string() {
    let r = rename(REG_LOOKUP, "c3");
    assert_by_outcome(&r, &r.out, "setup()", 1);
    assert!(!r.out.stdout.lines().any(|l| l.starts_with("tier strict")), "{}", r.shown(&r.out));
}

/// `CHECK(::f(k)==3)` renamed: the rename edits the name alone, and the
/// pre claim needs the reference's whole written range, qualifier included
/// (`check_pre_string_claims`, WP-188). The literal stays strict and the
/// rename is refused: fail closed, never accepted. The refusal is counted
/// apart (§7.4 `string_qualified_name`): one site in one observer.
#[test]
fn wp285_qualified_rename_fails_closed_with_its_own_reason() {
    let r = rename(QUALIFIED, "rename");
    assert_refused(&r, &r.out, "changed", "t()");
    let shown = r.shown(&r.out);
    let note = "note: stringised qualified name refused: sites 1, observers 1";
    assert!(r.out.stdout.lines().any(|l| l == note), "{shown}");
}

/// A literal made by concatenating a written literal and `#e`.
#[test]
fn wp285_concat_right_is_by_outcome() {
    let r = rename(CONCAT, "right");
    assert_by_outcome(&r, &r.out, "t()", 1);
}

/// `#` in a nested macro, reached through plain argument hops.
#[test]
fn wp285_nested_right_is_by_outcome() {
    let r = rename(NESTED, "right");
    assert_by_outcome(&r, &r.out, "t()", 1);
}

// ----- wrong images of `check` --------------------------------------------------------------

/// 4.7 row 1, attack "a second unclaimed edit in the same argument": `k`
/// becomes `::k` (the same variable) beside the claimed edit.
#[test]
fn wp285_check_second_name_altered_is_changed() {
    let r = rename(CHECK, "second-name");
    let mut set = r.set();
    let at = r.at(&set, "k)==3", 0);
    put(&mut set, (at.0, at.1, at.1 + 1), vec![literal("::k")]);
    assert_refused(&r, &r.check(&set), "changed", "t()");
}

/// 4.7 row 2: the mark is wider than the name, the edit also changes an
/// operator inside the argument (`==` to `!=`).
#[test]
fn wp285_check_operator_in_the_edit_is_changed() {
    let r = rename(CHECK, "operator");
    let mut set = r.set();
    let at = r.at(&set, "f(k)==", 0);
    let pieces = vec![spelled(&set, "renamed"), literal("(k)!=")];
    put(&mut set, at, pieces);
    assert_refused(&r, &r.check(&set), "changed", "t()");
}

/// Attack: the spelled piece itself is wider than the name
/// (`renamed(k)==` as one spelled piece, the operator unchanged).
#[test]
fn wp285_check_mark_wider_than_the_name_is_changed() {
    let r = rename(CHECK, "wider");
    let mut set = r.set();
    let at = r.at(&set, "f(k)==", 0);
    let pieces = vec![spelled(&set, "renamed(k)==")];
    put(&mut set, at, pieces);
    assert_refused(&r, &r.check(&set), "changed", "t()");
}

/// 4.7 row 3: whitespace between the argument's tokens changes the made
/// string, with no marked token there.
#[test]
fn wp285_check_whitespace_outside_the_mark_is_changed() {
    let r = rename(CHECK, "whitespace");
    let mut set = r.set();
    let at = r.at(&set, "==3", 0);
    put(&mut set, (at.0, at.1, at.1 + 2), vec![literal(" ==")]);
    assert_refused(&r, &r.check(&set), "changed", "t()");
}

/// 4.7 row 3: a comment between the argument's tokens (a space in the
/// made string).
#[test]
fn wp285_check_comment_outside_the_mark_is_changed() {
    let r = rename(CHECK, "comment");
    let mut set = r.set();
    let at = r.at(&set, "==3", 0);
    put(&mut set, (at.0, at.1, at.1 + 2), vec![literal("/**/==")]);
    assert_refused(&r, &r.check(&set), "changed", "t()");
}

/// C2 (post side): a hand-built spelled piece `::renamed` puts a qualifier
/// into the literal; the name denotes the same function, but the mark is
/// not exactly the name.
#[test]
fn wp285_check_qualifier_in_the_post_mark_is_changed() {
    let r = rename(CHECK, "post-qualifier");
    let mut set = r.set();
    let at = r.at(&set, "f(k)==", 0);
    let at = (at.0, at.1, at.1 + 1);
    let pieces = vec![spelled(&set, "::renamed")];
    put(&mut set, at, pieces);
    assert_refused(&r, &r.check(&set), "changed", "t()");
}

/// C2 (pre side), and 4.7 row 10 (a claim that fails in the pre parse
/// only): the edit's range takes the qualifier of `::f` with the name, so
/// the literal loses it; the post name is exact and denotes the function.
#[test]
fn wp285_qualified_qualifier_in_the_pre_mark_is_changed() {
    let r = rename(QUALIFIED, "pre-qualifier");
    let mut set = r.set();
    let at = r.at(&set, "::f(k)", 0);
    let at = (at.0, at.1, at.1 + 3);
    let pieces = vec![spelled(&set, "renamed")];
    put(&mut set, at, pieces);
    assert_refused(&r, &r.check(&set), "changed", "t()");
}

/// Attack: the literal is made by concatenation, and the written piece
/// beside `#e` is changed too.
#[test]
fn wp285_concat_written_piece_changed_is_changed() {
    let r = rename(CONCAT, "written-piece");
    let mut set = r.set();
    let at = r.at(&set, "\"x: \"", 0);
    put(&mut set, at, vec![literal("\"y: \"")]);
    assert_refused(&r, &r.check(&set), "changed", "t()");
}

// ----- wrong images that the rename itself makes ----------------------------------------

/// 4.7 row 5: `sizeof(#e)`, the bound is used.
#[test]
fn wp285_bound_sizeof_is_changed() {
    let r = rename(BOUND_SIZEOF, "wrong");
    assert_refused(&r, &r.out, "changed", "t()");
}

/// 4.7 row 5: a template deduced from `const char (&)[N]` is selected.
#[test]
fn wp285_bound_template_is_changed() {
    let r = rename(BOUND_TEMPLATE, "wrong");
    assert_refused(&r, &r.out, "changed", "t()");
}

/// 4.7 row 5: `auto &r = #e`.
#[test]
fn wp285_bound_auto_ref_is_changed() {
    let r = rename(BOUND_AUTO_REF, "wrong");
    assert_refused(&r, &r.out, "changed", "t()");
}

/// 4.7 row 7: the viability of a candidate depends on the bound
/// (`const char (&)[8]`), and the selection changes to `check(bool, ...)`.
#[test]
fn wp285_viability_is_changed() {
    let r = rename(VIABILITY, "wrong");
    assert_refused(&r, &r.out, "changed", "t()");
}

/// `#` in a nested macro whose stringized tokens come from another macro's
/// body (`CHECK(CALL)`, `CALL` expanded before `STR(e)` stringizes it),
/// reached through plain argument hops. The rename refuses the site
/// (`macro_body`). A hand-built set that edits the body's `f` with a claim
/// is accepted by outcome: the made string is the spelling of the
/// argument's tokens, the edited token is the claimed name, and its claim
/// holds in this expansion on both sides (§4.4; the same under a
/// namespace rule). The declaration's edit is literal, so the run has
/// one obligation, the body's.
#[test]
fn wp285_nested_body_claimed_body_token_is_by_outcome() {
    let (r, set) = nested_body_set(&[]);
    assert_by_outcome(&r, &r.check(&set), "w()", 1);
}

/// The wrong twin of [`wp285_nested_body_claimed_body_token_is_by_outcome`]:
/// the same hand-built set, and also `3` in `CALL`'s body, a token no
/// claim names, edited to `(3)` by a literal edit. The value is the same;
/// the made string is not (`f(k)==(3)`), and the changed bytes are outside
/// every mark: `w()` is `changed`.
#[test]
fn wp285_nested_body_unclaimed_body_token_is_changed() {
    let (r, set) = nested_body_set(&[("==3", 2, 3, "(3)")]);
    assert_refused(&r, &r.check(&set), "changed", "w()");
}

/// The rename of `gstr-any/nested-body` (refused, `macro_body`) and a
/// hand-built set: the declaration's `f` edited by a literal, the body's
/// `f` of `CALL` by a piece spelled for the refused subject (its claim),
/// and, for each `(needle, lo, hi, text)` of `extra`, bytes `lo..hi` of the
/// first `needle` in `pre/m.cpp` edited by the literal `text`.
fn nested_body_set(extra: &[(&str, usize, usize, &str)]) -> (Renamed, EditSet) {
    let r = rename(NESTED_BODY, if extra.is_empty() { "hand-built" } else { "hand-built-wrong" });
    let shown = r.shown(&r.out);
    assert!(r.out.stdout.lines().any(|l| l == "state refused"), "{shown}");
    assert!(r.out.stdout.contains("refusal site_refused macro_body: "), "{shown}");
    let mut set = r.set();
    let at = r.at(&set, "f(k)==3", 0);
    let at = (at.0, at.1, at.1 + 1);
    let mut decl = r.at(&set, "f(int x)", 0);
    decl.2 = decl.1 + 1;
    // The refused set has no edit: build all of them from nothing.
    let key = refused_key(&set);
    set.state = slip_model::editset::SetState::Accepted;
    set.refusals.clear();
    let body = Piece::Spelled { key, text: b"renamed".to_vec() };
    let mut places = vec![(decl, literal("renamed")), (at, body)];
    for &(needle, lo, hi, text) in extra {
        let found = r.at(&set, needle, 0);
        places.push(((found.0, found.1 + lo as u64, found.1 + hi as u64), literal(text)));
    }
    for (place, piece) in places {
        set.edits.push(Edit {
            file: place.0,
            lo: place.1,
            hi: place.2,
            pieces: vec![piece],
            subjects: vec![],
            tiers: tiers::T0,
            macro_site: None,
            notes: vec![],
            observers: 1,
            votes: 1,
            first: vec![],
        });
    }
    set.edits.sort_by_key(|e| (e.file, e.lo));
    (r, set)
}

/// 4.7 row 8: G-pat stays behind the namespace rule. The rename adds
/// `renamed(int)` to the overload set of `renamed(1)` in `u()`, which now
/// selects it over `m::renamed(long)`: `u()` is `changed`. Without a
/// namespace rule no set site is recorded, so the set arm's rule
/// condition is not reached at this level
/// (`step_2r_kills_m8_namespace_rule_not_used` kills that mutant).
#[test]
fn wp285_set_site_stays_changed() {
    let r = rename(SET_SITE, "wrong");
    let shown = r.shown(&r.out);
    assert_eq!(r.out.code(), Some(1), "{shown}");
    assert!(r.out.stdout.lines().any(|l| l == "state not_verified"), "{shown}");
    assert!(line(&r.out, "tier ").is_some_and(|l| l.starts_with("tier not_accepted: ")), "{shown}");
    assert!(r.out.stdout.lines().any(|l| l.starts_with("finding changed u(): ")), "{shown}");
}

// ----- wrong images of a claim ------------------------------------------------------------

/// 4.7 row 4: a parameter used only as `#x`, never substituted: an edit of
/// `NAME(f)` has a claim no parse can hold. The rename itself leaves it.
#[test]
fn wp285_never_substituted_fails_closed() {
    let r = rename(NEVER_SUBSTITUTED, "wrong");
    let mut set = r.set();
    let at = r.at(&set, "NAME(f)", 0);
    let at = (at.0, at.1 + 5, at.1 + 6);
    let pieces = vec![spelled(&set, "renamed")];
    put(&mut set, at, pieces);
    let out = r.check(&set);
    let shown = r.shown(&out);
    assert_eq!(out.code(), Some(1), "{shown}");
    assert!(out.stdout.lines().any(|l| l == "state not_verified"), "{shown}");
    assert!(line(&out, "tier ").is_some_and(|l| l.starts_with("tier not_accepted: ")), "{shown}");
}

/// 4.7 row 6: the same spelling in another expansion denotes another
/// entity (`n::f` in `n::h`): a claim of `::f` there fails.
#[test]
fn wp285_other_entity_is_changed() {
    let r = rename(OTHER_ENTITY, "wrong");
    let mut set = r.set();
    let at = r.at(&set, "f(k)==4", 0);
    let at = (at.0, at.1, at.1 + 1);
    let pieces = vec![spelled(&set, "renamed")];
    put(&mut set, at, pieces);
    let out = r.check(&set);
    let shown = r.shown(&out);
    assert_eq!(out.code(), Some(1), "{shown}");
    assert!(out.stdout.lines().any(|l| l == "state not_verified"), "{shown}");
    assert!(line(&out, "tier ").is_some_and(|l| l.starts_with("tier not_accepted: ")), "{shown}");
}

/// C1 end to end: without a namespace rule no failed attempt is decided.
/// In one observer, `t()`'s `CHECK(f(k)==3)` is accepted by G-str, and the
/// rename of the template `f` to `renamed` adds it to the candidates of
/// `renamed(1)` in `u()`, where it fails in substitution (`int::type`): a
/// failed attempt in the post-image only. The call still selects
/// `m::renamed(long)`, so its holder `u()` is the same in both images; a
/// namespace rule would discharge the attempt through it. Without one it
/// stays a `derived_changed` finding whose reason is `attempt/no-context`
/// (`spec/verify.md` §4 step 3, §4 step 5 "Blame").
#[test]
fn wp285_attempt_beside_a_string_is_not_discharged_without_a_namespace_rule() {
    let r = rename_with(ATTEMPT_KEPT, "wrong", &["--report", "report.json"]);
    let shown = r.shown(&r.out);
    assert_eq!(r.out.code(), Some(1), "{shown}");
    assert!(r.out.stdout.lines().any(|l| l == "state not_verified"), "{shown}");
    assert!(line(&r.out, "tier ").is_some_and(|l| l.starts_with("tier not_accepted: ")), "{shown}");
    // The string is accepted by G-str: the attempt alone refuses.
    let note =
        format!("note: stringised argument changed {} t() (1)", path_str(&r.pre.join("m.cpp")));
    assert!(r.out.stdout.lines().any(|l| l == note), "{note}: {shown}");
    let findings: Vec<&str> = r.out.stdout.lines().filter(|l| l.starts_with("finding ")).collect();
    assert_eq!(findings.len(), 1, "{shown}");
    assert!(
        findings[0].starts_with("finding derived_changed bindings in deduction of ")
            && findings[0].contains(" renamed("),
        "{shown}"
    );
    let bytes = std::fs::read(r.work.join("report.json")).expect("report.json");
    let report = slip_model::json::parse(&bytes).expect("the report");
    let classes: Vec<(String, u64)> = report
        .get("classes")
        .and_then(slip_model::json::Value::as_array)
        .expect("classes")
        .iter()
        .map(|c| {
            let class = c.get("class").and_then(slip_model::json::Value::as_str).expect("a class");
            (
                class.to_owned(),
                c.get("keys").and_then(slip_model::json::Value::as_u64).expect("keys"),
            )
        })
        .collect();
    assert_eq!(classes, [("derived_changed attempt/no-context".to_owned(), 1)], "{shown}");
}
