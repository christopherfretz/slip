//! WP-248 (195-K K1): the placement world π and the row census, no edits
//! (`docs/wp/WP-248.md`, `spec/migrate.md` §11.1–§11.3, design
//! `docs/design/notes/195k-requalify-propose-then-judge.md` §2.2–§2.5).

mod common;

use slip_kiln::whole_sets::WholeSets as _;
use std::collections::BTreeMap;
use std::fmt::Write as _;

use slip_digest::query::Keys;
use slip_kiln::ParseOptions;
use slip_kiln::Unit;
use slip_kiln::kiln::ast::written_refs::{QualStep, REF_DEPENDENT, WrittenRefId};
use slip_kiln::kiln::source::{FileId, Loc};
use slip_kiln::ranges;
use slip_kiln::sites::{Located, Sites};
use slip_kiln::tree::Tree;
use slip_model::edits::{Edits, Piece, PinEntry, PinSite, Reason, Stance, tiers};
use slip_model::hash::content_digest;
use slip_model::migrate::{
    BasisLookup, BasisRoot, BlockDisposition, BlockRefusal, BlockRefusalKind, FileBasisPart,
    MigrateRule, Policy,
};
use slip_model::transform::Ownership;
use slip_model::{Digest, Observer, Phase};
use slip_reduce::Shards;
use slip_reduce::fold::{BlobStore, FileSource, FoldOptions, Wraps, fold};
use slip_refactor::relocate::blocks::{MigrateClaimBuilder, plan_blocks};
use slip_refactor::relocate::requalify::rejected::{SPELL_NOTE, SpellRejected};
use slip_refactor::relocate::requalify::{
    BodySite, Cause, ContestTally, Judge, JudgeAction, JudgeCertificate, JudgeRung, JudgeSite,
    PostReason, Proposal, RefusedRoot, RowClass, Side, World, census_unit, survey_unit,
    write_claims_declining,
};
use slip_refactor::relocate::{BlobSink, extract_facts, publish_facts};

/// The rule `<from> ⇒ <parent of from>::acme`.
fn rule_from(from: &str) -> MigrateRule {
    let to =
        from.rsplit_once("::").map_or_else(|| "acme".to_owned(), |(p, _)| format!("{p}::acme"));
    MigrateRule::parse(from, &to).unwrap()
}

#[derive(Default)]
struct TestStore(BTreeMap<Digest, Vec<u8>>);

impl BlobSink for TestStore {
    fn has_blob(&self, id: &Digest) -> Result<bool, String> {
        Ok(self.0.contains_key(id))
    }
    fn put_blob(&mut self, id: &Digest, bytes: &[u8]) -> Result<(), String> {
        self.0.insert(*id, bytes.to_vec());
        Ok(())
    }
}

impl BlobStore for TestStore {
    fn get(&self, id: &Digest) -> Result<Option<Vec<u8>>, String> {
        Ok(self.0.get(id).cloned())
    }
}

struct TestFiles(BTreeMap<Vec<u8>, Vec<u8>>);

impl FileSource for TestFiles {
    fn read_file(&self, path: &[u8]) -> Result<Option<Vec<u8>>, String> {
        Ok(self.0.get(path).cloned())
    }
}

struct TestShards(Vec<(Digest, Vec<u8>)>);

impl Shards for TestShards {
    fn open(&self, i: usize) -> Result<Option<Vec<u8>>, String> {
        Ok(Some(self.0[i].1.clone()))
    }
    fn len(&self) -> usize {
        self.0.len()
    }
    fn observer(&self, i: usize) -> Digest {
        self.0[i].0
    }
}

/// One row as a test sees it.
#[derive(Clone, Debug)]
struct RowView {
    file: String,
    line: u32,
    /// The whole written name (qualifier included), or `<macro>`.
    text: String,
    role: &'static str,
    class: RowClass,
    proposal: Proposal,
    /// `spell_<side> <namespace>` for a spell.
    proposal_text: String,
    /// The target view of a spell (its namespace's display name), else empty.
    view: String,
    /// Kiln's facts P0 reads: dependence, route state and found declarations,
    /// the definition's found set, `found` and `entity`.
    facts: String,
    /// Whether the row has a claim site (§11.3: class D and N rows only).
    site: bool,
    /// Whether it is the callee of a dependent call that the judged search gives a path (WP-973).
    template_id: bool,
    /// The cause of an `unseen` outcome (253r2 §2.6), by its counter name.
    unseen: Option<&'static str>,
}

/// One declaration's π as a test sees it.
#[derive(Clone, Debug)]
struct DeclView {
    name: String,
    line: u32,
    side: Side,
}

/// What one observer's round-1 pass returns.
#[derive(Debug)]
struct Seen {
    _fixture: Option<std::sync::Arc<(Tree, case_scratch::Scratch)>>,
    rows: Vec<RowView>,
    decls: Vec<DeclView>,
    /// π of every declaration with no `decl_extents` row for which Kiln records
    /// `instantiated_from` (WP-389), by display name; `line` is its pattern's.
    instances: Vec<DeclView>,
    h_violations: Vec<String>,
    counters: BTreeMap<String, u64>,
    census: Result<(), String>,
    sites: Vec<slip_refactor::relocate::requalify::SiteProposal>,
    /// The owned macro-body sites whose P0 is `Spell` (WP-253).
    body_sites: Vec<BodySite>,
    /// The unit's round label: whether its plan refuses something, and the root
    /// openings it refuses (WP-253 item 6).
    refused: bool,
    refused_roots: Vec<RefusedRoot>,
    refused_nested: Vec<RefusedRoot>,
    /// The survey's error, when it failed (every other field is then empty).
    survey_error: Option<String>,
    /// `World::build` on the plan plus one insertion claim (F2).
    insertion_build: Result<(), String>,
    /// Every root opening whose name is not a tier-0 file token (F8).
    macro_roots: Vec<MacroRoot>,
    /// `World::build` on the plan plus each of the case's planted `replace`s.
    planted: Vec<Result<(), String>>,
    /// The requalifier's claims on the unwaived plan (WP-249), or its error.
    claims: Result<Claims, String>,
    /// The fold's block refusals, as (file base name, kind), in file then block order
    /// (set by [`run`]; review 245 MF-1).
    fold_refusals: Vec<(String, BlockRefusalKind)>,
}

/// The requalifier's claims on one unit, and the counters its claim pass adds
/// (`m4.rq.pin_none.*`, WP-378).
#[derive(Debug)]
struct Claims {
    views: Vec<ClaimView>,
    counters: BTreeMap<String, u64>,
    judge_sites: Vec<JudgeSite>,
}

/// One claim of the requalifier (WP-249), as a test reads it.
#[derive(Debug, Clone)]
struct ClaimView {
    /// Offset of the claimed text in the original file.
    lo: u64,
    /// The file's base name and the claimed text.
    file: String,
    text: String,
    stance: Stance,
    reason: Reason,
    /// The pieces' text, for a replace.
    image: String,
    /// The refusal's pins, by display name (empty: `pin none`).
    pins: Vec<String>,
    /// The claim's tier bits (`spec/edits.md` §4.2).
    tiers: u64,
    /// The derivations it stands for (§4.3).
    votes: u64,
    /// Its notes, as text.
    notes: Vec<String>,
    /// WP-404: the `spell_rejected` codes noted at its site.
    spell: Vec<String>,
    /// WP-469: whether a replace's last name piece (its anchor) carries a
    /// key; `None` when it has no name piece.
    anchor_keyed: Option<bool>,
}

#[test]
fn judge_sidecar_uses_exact_owned_plain_sites_without_changing_claims() {
    const SOURCE: &str = "namespace legacy { int v; int inside() { return v; } }\n\
                          int f() { return legacy::v; }\n\
                          #define NAME legacy::v\n\
                          int g() { return NAME; }\n";
    let c = Case {
        name: "rq-judge-sidecar",
        files: &[("a.cpp", SOURCE)],
        readonly: None,
        policy: "",
        mains: &["a.cpp"],
        patch_a: None,
        from: "legacy",
        plants: &[],
        wraps: Wraps::Wired,
        whole: false,
        decline: &[],
    };
    let mut seen = run_with_judge_sites(&c, true);
    let claims = seen.pop().unwrap().claims.unwrap();
    let offered = |lo, hi| claims.judge_sites.iter().find(|s| (s.lo, s.hi) == (lo, hi));
    let ordinary = u32::try_from(SOURCE.find("legacy::v").unwrap()).unwrap();
    let exact = offered(ordinary, ordinary + 9).unwrap();
    assert_eq!(exact.file.content, content_digest(SOURCE.as_bytes()));
    assert_eq!(exact.original, Stance::Replace);
    assert_eq!(exact.start, JudgeRung::Reroot);
    assert!(exact.candidates.iter().any(|c| {
        c.rung == JudgeRung::Reroot
            && c.action == JudgeAction::Replace(b"acme::v".to_vec())
            && c.check == JudgeCertificate::Plan
    }));
    let keep = u32::try_from(SOURCE.find("return v").unwrap()).unwrap() + 7;
    let keep = offered(keep, keep + 1).unwrap();
    assert_eq!(keep.start, JudgeRung::Keep);
    assert_eq!(keep.original, Stance::Keep);
    assert_eq!(keep.candidates[0].action, JudgeAction::Keep);
    assert_eq!(keep.candidates[0].expected, exact.candidates[0].expected);
    let body = u32::try_from(SOURCE.rfind("legacy::v").unwrap()).unwrap();
    assert!(offered(body, body + 9).is_none());
}

/// The candidates for the target of an alias whose spelling is not certified: a macro use in
/// the moved opening leaves the lookup in the image unknown. Each names the namespace itself,
/// not a member of it with the same name. C++20.
#[test]
fn an_uncertified_alias_target_has_candidates_that_name_the_namespace() {
    const SOURCE: &str = "#define SAME(x) x\n\
                          namespace legacy::in { inline int f(int v) { return SAME(v); } }\n\
                          namespace L = legacy::in;\n\
                          int u() { return L::f(1); }\n";
    let c = Case {
        name: "alias-target-candidates",
        files: &[("a.cpp", SOURCE)],
        readonly: None,
        policy: "",
        mains: &["a.cpp"],
        patch_a: None,
        from: "legacy",
        plants: &[],
        wraps: Wraps::Wired,
        whole: false,
        decline: &[],
    };
    let mut seen = run_with_judge_sites(&c, true);
    let claims = seen.pop().unwrap().claims.unwrap();
    let at = SOURCE.find("legacy::in;").unwrap();
    let site = claims.judge_sites.iter().find(|s| s.lo as usize == at);
    let site = site.unwrap_or_else(|| panic!("{:#?}", claims.judge_sites));
    assert_eq!(site.original, Stance::Refuse);
    let candidates = site.candidates.iter().map(|c| match &c.action {
        JudgeAction::Replace(text) => (c.rung, String::from_utf8_lossy(text)),
        JudgeAction::Keep => (c.rung, "keep".into()),
    });
    let expected = [
        (JudgeRung::Reroot, "acme::in".into()),
        (JudgeRung::Full, "acme::in".into()),
        (JudgeRung::Rooted, "::acme::in".into()),
    ];
    assert_eq!(candidates.collect::<Vec<_>>(), expected);
}

/// WP-1045: so has the name of a using-directive, where the destination is declared already.
/// The last component is written once.
#[test]
fn a_directive_has_candidates_that_name_the_namespace() {
    const SOURCE: &str = "namespace acme::in { inline int there() { return 1; } }\n\
                          namespace legacy::in { inline int f() { return 1; } }\n\
                          using namespace legacy;\n\
                          using namespace in;\n\
                          int u() { return f(); }\n";
    let c = Case {
        name: "directive-candidates",
        files: &[("a.cpp", SOURCE)],
        readonly: None,
        policy: "",
        mains: &["a.cpp"],
        patch_a: None,
        from: "legacy",
        plants: &[],
        wraps: Wraps::Wired,
        whole: false,
        decline: &[],
    };
    let mut seen = run_with_judge_sites(&c, true);
    let claims = seen.pop().unwrap().claims.unwrap();
    let at = SOURCE.find("in;").unwrap();
    let site = claims.judge_sites.iter().find(|s| s.lo as usize == at);
    let site = site.unwrap_or_else(|| panic!("{:#?}", claims.judge_sites));
    let candidates = site.candidates.iter().map(|c| match &c.action {
        JudgeAction::Replace(text) => String::from_utf8_lossy(text),
        JudgeAction::Keep => "keep".into(),
    });
    assert_eq!(candidates.collect::<Vec<_>>(), ["keep", "acme::in", "::acme::in"]);
}

/// WP-630. What a template's definition finds for a name that a specialization can look
/// up again gives the judge something to try, unless a base of the object can hide the
/// name: the class of `n` has a base `T`, and the class of `t` is not known at all. The
/// claim stays the refusal it is without a judge, with the same pins, and no candidate
/// has the plan's certificate.
#[test]
fn wp630_definition_only_routes_offer_and_never_certify() {
    const SOURCE: &str = "namespace legacy { struct B { int m() { return 4; } }; }\n\
                          template <class T> struct A {};\n\
                          template <class T> struct C : A<T>, legacy::B {\n\
                          int g() { return this->legacy::B::m(); }\n};\n\
                          template <class T> int f(T) {\n\
                          struct L : legacy::B {} l;\nreturn l.legacy::B::m();\n}\n\
                          template <class T> int k(T) {\n\
                          struct N : T, legacy::B {} n;\nreturn n.legacy::B::m();\n}\n\
                          template <class T> int h(T t) { return t.legacy::B::m(); }\n";
    let c = Case {
        name: "wp630-definition-only",
        files: &[("a.cpp", SOURCE)],
        readonly: None,
        policy: "",
        mains: &["a.cpp"],
        patch_a: None,
        from: "legacy",
        plants: &[],
        wraps: Wraps::Wired,
        whole: false,
        decline: &[],
    };
    let mut seen = run_with_judge_sites(&c, true);
    let claims = seen.pop().unwrap().claims.unwrap();
    for (written, offered) in [("this->", true), ("l.", true), ("n.", false), ("t.", false)] {
        let at = SOURCE.find(&format!("{written}legacy::B::m")).unwrap() + written.len();
        let site = u32::try_from(at).unwrap();
        let site = claims.judge_sites.iter().find(|s| (s.lo, s.hi) == (site, site + 9));
        assert_eq!(site.is_some(), offered, "{written}: {:#?}", claims.judge_sites);
        let Some(site) = site else { continue };
        assert_eq!(site.original, Stance::Refuse, "{written}");
        let replaced = JudgeAction::Replace(b"acme::B".to_vec());
        assert!(site.candidates.iter().any(|c| c.action == replaced), "{written}: {site:#?}");
        for candidate in &site.candidates {
            let judged = JudgeCertificate::Post(PostReason::DefinitionOnlyRoutes);
            assert_eq!(candidate.check, judged, "{written}: {site:#?}");
        }
    }
}

/// WP-630. A record can be complete and ambiguous (Kiln's `DefOnlyRoutes::ambiguous`):
/// two using-directives, or two inline namespaces, find a class template each, both are
/// listed, and the unit is ill-formed. Such a record names no declaration, and the judge
/// gets nothing to try. Without the second one it does. A run never comes so far, since
/// the fold accepts no unit with an error. C++20.
#[test]
fn wp630_an_ambiguous_definition_only_record_gives_no_proposal() {
    const DIRECTIVES: &str = "namespace legacy {\n\
                              namespace a { template <class> struct TB { int m() { return 1; } }; }\n\
                              namespace b { template <class> struct TB { int m() { return 2; } }; }\n\
                              using namespace a;\n#ifdef BOTH\nusing namespace b;\n#endif\n}\n";
    const INLINE: &str = "namespace legacy {\n\
                          inline namespace a { template <class> struct TB { int m() { return 1; } }; }\n\
                          #ifdef BOTH\ninline\n#endif\n\
                          namespace b { template <class> struct TB { int m() { return 2; } }; }\n}\n";
    for (name, namespaces) in
        [("wp630-ambiguous-directives", DIRECTIVES), ("wp630-ambiguous-inline", INLINE)]
    {
        ambiguous_record(name, namespaces);
    }
}

fn ambiguous_record(name: &str, namespaces: &str) {
    let source = format!(
        "{namespaces}template <class T> struct A {{}};\n\
         template <class T> struct C : A<T>, legacy::a::TB<int> {{\n\
         int g() {{ return this->legacy::TB<int>::m(); }}\n}};\n"
    );
    let c = Case {
        name,
        files: &[("a.cpp", &source)],
        readonly: None,
        policy: "",
        mains: &["a.cpp"],
        patch_a: None,
        from: "legacy",
        plants: &[],
        wraps: Wraps::Wired,
        whole: false,
        decline: &[],
    };
    let at = u32::try_from(source.find("legacy::TB<int>::m").unwrap()).unwrap();
    for (arguments, record, offered) in [
        (&[][..], "dependent-base/yes", true),
        (&["-DBOTH"], "dependent-base/yes complete-ambiguous", false),
    ] {
        let seen = run_with_arguments(&c, true, arguments).pop().unwrap();
        let records: Vec<_> = seen
            .rows
            .iter()
            .filter_map(|row| Some((row.text.as_str(), row.facts.split_once(" only=")?.1)))
            .collect();
        assert_eq!(records, [("legacy", "dependent-base/yes"), ("legacy::TB", record)], "{name}");
        let claims = seen.claims.unwrap();
        let site = claims.judge_sites.iter().find(|s| s.lo == at);
        assert_eq!(site.is_some(), offered, "{name}: {arguments:?}: {:#?}", claims.judge_sites);
    }
}

/// WP-630. What Kiln says of the object of a member access (`spec/ast.md` §18.16.9), as
/// the proposal rule reads it: why a specialization can look the qualifier up again, and
/// whether the object's class has a dependent base. A member class of the template and
/// the template itself count as one. An undefined class is not known. C++20.
#[test]
fn wp630_what_kiln_says_of_the_objects_bases() {
    const LINES: [(&str, &str); 18] = [
        ("namespace legacy { struct B { int m() { return 4; } }; }", ""),
        ("struct Z {};", ""),
        ("template <class T> struct O : T, legacy::B {", ""),
        (
            "struct P {}; struct Q : legacy::B {}; struct R : P, legacy::B {}; struct S; struct N;",
            "",
        ),
        ("int g() { return this->legacy::B::m(); }", "dependent-base/yes"),
        ("int q(Q *q) { return q->legacy::B::m(); }", "templated-class/no"),
        ("int r(R *r) { return r->legacy::B::m(); }", "templated-class/yes"),
        ("int s(S *s) { return s->legacy::B::m(); }", "templated-class/unknown"),
        ("int n(N *n);", ""),
        ("};", ""),
        ("template <class T> struct O<T>::N : O<T> {};", ""),
        (
            "template <class T> int O<T>::n(N *n) { return n->legacy::B::m(); }",
            "templated-class/yes",
        ),
        (
            "template <class T> int a(T) { struct L : T, legacy::B {} l; return l.legacy::B::m(); }",
            "templated-class/yes",
        ),
        (
            "template <class T> int b(T) { struct L : legacy::B {} l; return l.legacy::B::m(); }",
            "templated-class/no",
        ),
        (
            "template <class T> int c(T) { struct L : Z, legacy::B {} l; return l.legacy::B::m(); }",
            "templated-class/no",
        ),
        ("template <class T> int d(T t) { return t.legacy::B::m(); }", "dependent-object/unknown"),
        (
            "template <class T> int e(T) { O<T> o; return o.legacy::B::m(); }",
            "dependent-object/unknown",
        ),
        ("template <class T> struct O<T>::S : legacy::B {};", ""),
    ];
    let source = LINES.map(|(text, _)| format!("{text}\n")).concat();
    let seen = one("wp630-objects", &[("a.cpp", &source)], None, "");
    let mut said = vec![String::new(); LINES.len()];
    for row in &seen.rows {
        if let Some((_, only)) = row.facts.split_once(" only=") {
            only.clone_into(&mut said[row.line as usize - 1]);
        }
    }
    for ((text, expected), said) in LINES.iter().zip(said) {
        assert_eq!(said, *expected, "{text}");
    }
}

impl Seen {
    /// The requalifier's claims (panics on its error).
    fn claims(&self) -> &[ClaimView] {
        &self.claims.as_ref().unwrap_or_else(|e| panic!("write_claims: {e}")).views
    }

    /// The counters the requalifier's claim pass adds (panics on its error).
    fn claim_counters(&self) -> &BTreeMap<String, u64> {
        &self.claims.as_ref().unwrap_or_else(|e| panic!("write_claims: {e}")).counters
    }

    /// The one claim over `text` in `file`.
    fn claim(&self, file: &str, text: &str) -> &ClaimView {
        let found: Vec<&ClaimView> =
            self.claims().iter().filter(|c| c.file == file && c.text == text).collect();
        assert!(
            found.len() == 1,
            "expected one claim over `{text}` in {file}, got {}: {:#?}",
            found.len(),
            self.claims()
        );
        found[0]
    }
}

/// A root opening whose name is not a tier-0 file token, as the plan and the world
/// see it (WP-248 FR1, F8).
#[derive(Debug)]
struct MacroRoot {
    /// How Kiln's sites locate its name token.
    located: Located,
    /// Every claim of the unit's plan (unwaived): stance and reason.
    claims: Vec<(Stance, Reason)>,
    /// `World::build` once a `replace` is planted where a rename of it would be
    /// written: the token's file range (tier 1), or the token as spelled in the
    /// macro body (tier 2, 193-G2).
    planted: Result<(), String>,
}

impl Seen {
    fn row(&self, line: u32, text: &str) -> &RowView {
        let found: Vec<&RowView> =
            self.rows.iter().filter(|r| r.line == line && r.text == text).collect();
        assert!(
            found.len() == 1,
            "expected exactly one row `{text}` on line {line}, got {}: rows {:#?}",
            found.len(),
            self.rows
        );
        found[0]
    }

    /// π of the instance with no text `name` whose pattern is on `line` (WP-389).
    fn instance_side(&self, name: &str, line: u32) -> Side {
        let found: Vec<&DeclView> =
            self.instances.iter().filter(|d| d.name == name && d.line == line).collect();
        assert!(found.len() == 1, "{name} line {line}: {:#?}", self.instances);
        found[0].side
    }

    fn side(&self, name: &str, line: u32) -> Side {
        let found: Vec<&DeclView> =
            self.decls.iter().filter(|d| d.name == name && d.line == line).collect();
        assert!(
            !found.is_empty(),
            "no declaration `{name}` on line {line}: decls {:#?}",
            self.decls
        );
        let s = found[0].side;
        assert!(found.iter().all(|d| d.side == s), "{name} line {line}: {found:?}");
        s
    }
}

/// A case: files (relative path, text), the read-only subdirectory (if any),
/// the policy, the observers' main files.
struct Case<'a> {
    name: &'a str,
    files: &'a [(&'a str, &'a str)],
    readonly: Option<&'a str>,
    policy: &'a str,
    mains: &'a [&'a str],
    /// A change to `a.cpp`'s basis part after the fold (a refusal the fold does not
    /// make from these files).
    patch_a: Option<fn(&mut FileBasisPart)>,
    /// The rule's `--from` (`legacy` unless a test says otherwise).
    from: &'a str,
    /// `replace` claims to plant in the main file, each alone on the waived plan:
    /// at the first `sub` inside the first `needle` (FR2 R1). A needle written
    /// `KEEP:<needle>` plants a `keep` there instead (FR3, M20).
    plants: &'a [(&'a str, &'a str)],
    /// The fold's wraps mode (WP-252). K1 cases fold `Wired`, as production does from
    /// WP-300: a mixed root is renamed with the plain wrap of its runs, or refused.
    wraps: Wraps,
    /// Every `Mixed` block of every basis part is patched to `AllMovers` with no run
    /// and no refusal: a mixed root renamed whole, the plan main had before WP-300
    /// (design 195-Ka §11 names `rq_world_mixed_run_unwired_is_m` and
    /// `rq_world_h_violation_fails_map`). A broken basis (RQ-1): the cases that read
    /// H's breaks (π `M`, σ `S`) are written against it.
    whole: bool,
    /// Written names (`<line>:<text>`, as [`RowView`] shows them) whose claim the
    /// requalifier declines by hand (WP-249 FU-1: `write_claims_declining`).
    decline: &'a [&'a str],
}

fn line_of(unit: &Unit<'_>, loc: Loc) -> (String, u32) {
    let sm = unit.sm();
    let exp = if loc.is_macro() { sm.expansion_loc(loc) } else { loc };
    match sm.line_col(exp) {
        Some(lc) => {
            let name = sm.file_name(lc.file);
            let base = name.rsplit('/').next().unwrap_or(name).to_owned();
            (base, lc.line)
        }
        None => ("<none>".to_owned(), 0),
    }
}

fn written_text(unit: &Unit<'_>, id: WrittenRefId) -> String {
    let sm = unit.sm();
    let wr = &unit.ast().written_refs;
    let r = wr.get(id);
    let lo = wr.qualified_lo(id);
    if lo.is_macro() || r.range.hi.is_macro() {
        return "<macro>".to_owned();
    }
    match (sm.offset_of(lo), sm.offset_of(r.range.hi)) {
        (Some((file, start)), Some((end_file, end))) if file == end_file && start <= end => {
            let text = sm.text(file);
            text.get(start as usize..end as usize).unwrap_or("<range>").to_owned()
        }
        _ => "<range>".to_owned(),
    }
}

type Basis = (BasisRoot, BTreeMap<Digest, Vec<u8>>);

/// What a test sees of a unit whose survey fails (`Seen::survey_error`).
fn failed_survey(e: String) -> Seen {
    Seen {
        _fixture: None,
        rows: Vec::new(),
        decls: Vec::new(),
        instances: Vec::new(),
        h_violations: Vec::new(),
        counters: BTreeMap::new(),
        census: Err(e.clone()),
        sites: Vec::new(),
        body_sites: Vec::new(),
        refused: false,
        refused_roots: Vec::new(),
        refused_nested: Vec::new(),
        survey_error: Some(e),
        insertion_build: Ok(()),
        macro_roots: Vec::new(),
        planted: Vec::new(),
        claims: Err("no survey".to_owned()),
        fold_refusals: Vec::new(),
    }
}

fn observe(
    unit: &Unit<'_>,
    own: &Ownership,
    basis: &Basis,
    r: &MigrateRule,
    plants: &[(String, String)],
    decline: &[String],
    collect_judge_sites: bool,
) -> Seen {
    let sp = |f: FileId| unit.real_path(f).map_or_else(Vec::new, <[u8]>::to_vec);
    let sites = Sites::new(unit, own);
    let fref = |f: FileId| sites.file_ref(f);
    let survey = match survey_unit(unit, r, own, &basis.0, &basis.1, &fref, &sp) {
        Ok(survey) => survey,
        Err(e) => return failed_survey(e),
    };
    let census = census_unit(unit, r, own, &basis.0, &basis.1, &fref, &sp).map(|_| ());
    let claims = claims_of(unit, own, basis, r, &fref, &sp, (decline, collect_judge_sites));

    // π of every declaration with an extent, through the public world.
    let builder = plan(unit, own, basis, r, &fref, &sp, true);
    let mut world = World::build(unit, r, own, &builder).unwrap();
    let ast = unit.ast();
    let insertion_build = insertion_build(unit, own, r, &fref);
    let macro_roots = macro_roots(unit, own, basis, r, &fref, &sp);
    let planted = plants
        .iter()
        .map(|(needle, sub)| {
            let main = unit.main_file().unwrap();
            let text = unit.sm().text(main);
            let (keep, needle) = match needle.strip_prefix("KEEP:") {
                Some(n) => (true, n),
                None => (false, needle.as_str()),
            };
            let at = text.find(needle).expect("the needle is in the main file");
            let lo = (at + needle.find(sub.as_str()).expect("sub is in the needle")) as u64;
            let hi = lo + sub.len() as u64;
            let mut b = plan(unit, own, basis, r, &fref, &sp, true);
            if keep {
                b.push_keep(main, lo, hi, tiers::T0, None, &fref).unwrap();
            } else {
                b.push_replace(main, lo, hi, Vec::new(), Vec::new(), tiers::T0, None, &fref)
                    .unwrap();
            }
            World::build(unit, r, own, &b).map(|_| ())
        })
        .collect();
    let (decls, instances) = placed(unit, &mut world);

    // Every row of Kiln's table, once each, in `WrittenRefId` order (§11.1, RQ-2).
    let ids: Vec<WrittenRefId> = survey.rows.iter().map(|row| row.id).collect();
    let table: Vec<WrittenRefId> = unit.ast().written_refs.iter().map(|(id, _)| id).collect();
    assert_eq!(ids, table, "rows are the table's, in WrittenRefId order");
    let rows = survey
        .rows
        .iter()
        .map(|row| {
            let wr = &ast.written_refs;
            let (file, line) = line_of(unit, wr.get(row.id).range.lo);
            let proposal_text = survey
                .sites
                .iter()
                .find(|s| row.site.is_some_and(|(_, lo, hi)| s.lo == lo && s.hi == hi))
                .map_or_else(|| row.proposal.name().to_owned(), |s| s.proposal.clone());
            RowView {
                file,
                line,
                text: written_text(unit, row.id),
                role: wr.get(row.id).role.spelling(),
                class: row.class,
                proposal: row.proposal,
                proposal_text,
                view: match row.proposal {
                    Proposal::Spell { view, .. } => slip_digest::display_name(ast, view),
                    Proposal::Keep
                    | Proposal::Reroot
                    | Proposal::Unseen
                    | Proposal::Split
                    | Proposal::ViewSplit
                    | Proposal::None
                    | Proposal::Prefix
                    | Proposal::Tail => String::new(),
                },
                facts: facts(unit, row.id),
                site: row.site.is_some(),
                template_id: row.template_id.is_some(),
                unseen: row.unseen.map(Cause::name),
            }
        })
        .collect();
    Seen {
        _fixture: None,
        rows,
        decls,
        instances,
        h_violations: survey.h_violations.iter().map(|v| v.unit.clone()).collect(),
        counters: survey.counters.iter().map(|c| (c.name.clone(), c.value)).collect(),
        census,
        sites: survey.sites.clone(),
        body_sites: survey.body_sites.clone(),
        refused: survey.refused,
        refused_roots: survey.refused_roots.clone(),
        refused_nested: survey.refused_nested.clone(),
        survey_error: None,
        insertion_build,
        macro_roots,
        planted,
        claims,
        fold_refusals: Vec::new(),
    }
}

/// π of every declaration with an extent, by display name and line, and of
/// every one with none for which Kiln records `instantiated_from` (WP-389),
/// by display name and its pattern's line.
fn placed(unit: &Unit<'_>, world: &mut World<'_>) -> (Vec<DeclView>, Vec<DeclView>) {
    let ast = unit.ast();
    let mut decls = Vec::new();
    let mut instances = Vec::new();
    for d in ast.decls.ids() {
        let mut view =
            |line| DeclView { name: slip_digest::display_name(ast, d), line, side: world.side(d) };
        if let Some(ext) = ast.decl_extents.get(d) {
            decls.push(view(line_of(unit, ext.name.lo).1));
        } else if let Some(pattern) = ast.instantiated_from(d) {
            instances.push(view(
                ast.decl_extents.get(pattern).map_or(0, |e| line_of(unit, e.name.lo).1),
            ));
        }
    }
    (decls, instances)
}

/// The requalifier's claims over the unwaived block plan (WP-249), with the anchors
/// written `<line>:<text>` in `decline` declined, and the counters the claim pass
/// adds.
fn claims_of(
    unit: &Unit<'_>,
    own: &Ownership,
    basis: &Basis,
    r: &MigrateRule,
    fref: &FileRefs<'_>,
    sp: &dyn Fn(FileId) -> Vec<u8>,
    (decline, collect_judge_sites): (&[String], bool),
) -> Result<Claims, String> {
    let mut b = try_plan(unit, own, basis, r, fref, sp, false)?;
    let input = slip_digest::Input {
        ast: unit.ast(),
        sm: unit.sm(),
        subject_path: sp,
        inclusions: unit.inclusions(),
    };
    let declined = |id: WrittenRefId| {
        let (_, line) = line_of(unit, unit.ast().written_refs.get(id).range.lo);
        let me = format!("{line}:{}", written_text(unit, id));
        decline.contains(&me)
    };
    let write = |builder: &mut MigrateClaimBuilder| {
        write_claims_declining(
            unit,
            r,
            own,
            &mut Keys::new(&input),
            &mut BasisLookup::new(&basis.0, &basis.1),
            fref,
            sp,
            builder,
            Judge::Deferred,
            &declined,
        )
    };
    let transform = content_digest(b"rq");
    let ordinary = if collect_judge_sites {
        let mut plain = b.clone();
        write(&mut plain)?;
        assert!(plain.take_judge_sites().is_empty());
        b.enable_judge_sites();
        b.enable_site_ladders();
        Some(plain.finish(transform))
    } else {
        None
    };
    write(&mut b)?;
    let judge_sites = b.take_judge_sites();
    let (edits, pins, counters) = b.finish(transform);
    if let Some((plain_edits, plain_pins, plain_counters)) = ordinary {
        assert_eq!(edits, plain_edits);
        assert_eq!(pins, plain_pins);
        assert_eq!(counters, plain_counters);
    }
    let counters = counters.into_iter().map(|c| (c.name, c.value)).collect();
    let views = claim_views(&edits, pins.as_deref().unwrap_or_default());
    Ok(Claims { views, counters, judge_sites })
}

fn claim_views(edits: &Edits, pins: &[PinEntry]) -> Vec<ClaimView> {
    edits
        .claims
        .iter()
        .map(|c| {
            let path = &edits.files[c.file as usize].path;
            let file = String::from_utf8_lossy(path).rsplit('/').next().unwrap_or("").to_owned();
            let bytes = std::fs::read(String::from_utf8_lossy(path).as_ref()).unwrap_or_default();
            let text =
                String::from_utf8_lossy(bytes.get(c.lo as usize..c.hi as usize).unwrap_or(b""))
                    .into_owned();
            let image = c
                .pieces
                .iter()
                .map(|p| match p {
                    Piece::Literal(t)
                    | Piece::Spelled { text: t, .. }
                    | Piece::Identifier { text: t, .. }
                    | Piece::Dependent { text: t, .. } => String::from_utf8_lossy(t).into_owned(),
                    Piece::Copy(_) => "<copy>".to_owned(),
                })
                .collect();
            let mut pinned: Vec<String> = pins
                .iter()
                .filter(|e| {
                    matches!(&e.site, PinSite::Range(pl)
                        if pl.file == c.file && pl.lo == c.lo && pl.hi == c.hi)
                })
                .flat_map(|e| e.pins.iter())
                .map(|k| {
                    edits
                        .subjects
                        .iter()
                        .find(|sub| sub.id == *k)
                        .map_or_else(|| format!("{k}"), |sub| sub.display.clone())
                })
                .collect();
            pinned.sort();
            pinned.dedup();
            ClaimView {
                lo: c.lo,
                file,
                text,
                stance: c.stance,
                reason: c.reason,
                image,
                pins: pinned,
                tiers: c.tiers,
                votes: c.votes,
                notes: c.notes.iter().map(|n| String::from_utf8_lossy(n).into_owned()).collect(),
                spell: edits
                    .reports
                    .iter()
                    .filter(|r| {
                        r.place.is_some_and(|p| (p.file, p.lo, p.hi) == (c.file, c.lo, c.hi))
                    })
                    .filter_map(|r| {
                        r.message
                            .strip_prefix(SPELL_NOTE.as_bytes())
                            .map(|code| String::from_utf8_lossy(code).into_owned())
                    })
                    .collect(),
                anchor_keyed: c.pieces.iter().rev().find_map(|p| match p {
                    Piece::Spelled { .. } => Some(true),
                    Piece::Identifier { key, .. } => Some(key.is_some()),
                    _ => None,
                }),
            }
        })
        .collect()
}

type FileRefs<'a> = dyn Fn(FileId) -> Option<slip_model::FileRef> + 'a;

/// `plan_blocks` for the unit into a fresh builder (waived when `waive`).
fn plan(
    unit: &Unit<'_>,
    own: &Ownership,
    basis: &Basis,
    r: &MigrateRule,
    fref: &FileRefs<'_>,
    sp: &dyn Fn(FileId) -> Vec<u8>,
    waive: bool,
) -> MigrateClaimBuilder {
    try_plan(unit, own, basis, r, fref, sp, waive).unwrap()
}

/// [`plan`], with `plan_blocks`' error returned.
fn try_plan(
    unit: &Unit<'_>,
    own: &Ownership,
    basis: &Basis,
    r: &MigrateRule,
    fref: &FileRefs<'_>,
    sp: &dyn Fn(FileId) -> Vec<u8>,
    waive: bool,
) -> Result<MigrateClaimBuilder, String> {
    let input = slip_digest::Input {
        ast: unit.ast(),
        sm: unit.sm(),
        subject_path: sp,
        inclusions: unit.inclusions(),
    };
    let mut keys = Keys::new(&input);
    let mut lookup = BasisLookup::new(&basis.0, &basis.1);
    let mut builder = MigrateClaimBuilder::new();
    if waive {
        builder.waive_unplanned();
    }
    plan_blocks(unit, r, own, &mut keys, &mut lookup, fref, sp, &mut builder)?;
    Ok(builder)
}

/// `World::build` on a builder holding one insertion claim (F2).
fn insertion_build(
    unit: &Unit<'_>,
    own: &Ownership,
    r: &MigrateRule,
    fref: &FileRefs<'_>,
) -> Result<(), String> {
    let mut b = MigrateClaimBuilder::new();
    let claim = slip_model::edits::InsertClaim {
        file: 0,
        at: 0,
        side: slip_model::edits::Side::Before,
        rank: 0,
        stance: slip_model::edits::InsertStance::Keep,
        token: None,
        pieces: Vec::new(),
        subjects: Vec::new(),
        reason: Reason::None,
        tiers: tiers::T0,
        macro_site: None,
        votes: 1,
        notes: Vec::new(),
    };
    b.push_insertion(unit.main_file().unwrap(), claim, None, fref).unwrap();
    World::build(unit, r, own, &b).map(|_| ())
}

/// Every root opening whose name is not a tier-0 file token (F8).
fn macro_roots(
    unit: &Unit<'_>,
    own: &Ownership,
    basis: &Basis,
    r: &MigrateRule,
    fref: &FileRefs<'_>,
    sp: &dyn Fn(FileId) -> Vec<u8>,
) -> Vec<MacroRoot> {
    let ast = unit.ast();
    let sites = Sites::new(unit, own);
    let from: Vec<String> =
        r.from.iter().map(|c| String::from_utf8_lossy(c).into_owned()).collect();
    let from = from.join("::");
    let mut out = Vec::new();
    for d in ast.decls.ids() {
        if ast.decls.get(d).kind() != slip_kiln::kiln::ast::decl::DeclKind::Namespace
            || slip_digest::display_name(ast, d) != from
        {
            continue;
        }
        let Some(ext) = ast.decl_extents.get(d) else { continue };
        let located = sites.name_token(ext.name, r.from.last().unwrap());
        let (plant, tier) = match located {
            Located::At { tier: tiers::T0, macro_site: None, .. } => continue,
            Located::At { file, lo, hi, tier, .. } => (Some((file, lo, hi)), tier),
            // A file token that is refused (a read-only header's opening,
            // `not_owned`): its own bytes, the refusal's `at`.
            Located::Refused {
                tier: tiers::T0, macro_site: None, at: Some((f, lo, hi)), ..
            } => (Some((f, lo, hi)), tiers::T2),
            Located::Refused { .. } => {
                let spelled = ranges::body_range(unit, ext.name)
                    .map(|b| (b.range.file, u64::from(b.range.lo), u64::from(b.range.hi)));
                (spelled, tiers::T2)
            }
        };
        let (pf, plo, phi) = plant.expect("a site to plant a replace at");
        let mut planted = plan(unit, own, basis, r, fref, sp, true);
        planted.push_replace(pf, plo, phi, Vec::new(), Vec::new(), tier, None, fref).unwrap();
        let planted = World::build(unit, r, own, &planted).map(|_| ());
        // The plan as written (these fixtures hold one root opening).
        let (edits, _, _) =
            plan(unit, own, basis, r, fref, sp, false).finish(content_digest(b"rq"));
        let claims = edits.claims.iter().map(|c| (c.stance, c.reason)).collect();
        out.push(MacroRoot { located, claims, planted });
    }
    out
}

/// Kiln's facts P0 reads for one row, for dumps and the `found()` order tests.
fn facts(unit: &Unit<'_>, id: WrittenRefId) -> String {
    let ast = unit.ast();
    let wr = &ast.written_refs;
    let r = wr.get(id);
    let name = |d: Option<slip_kiln::kiln::ast::ids::DeclId>| {
        d.map_or_else(|| "-".to_owned(), |d| slip_digest::display_name(ast, d))
    };
    // Each route's found declaration with where it is declared (Kiln's raw
    // visible declaration, §18.16.4: one of several redeclarations).
    let at = |d: slip_kiln::kiln::ast::ids::DeclId| {
        ast.decl_extents.get(d).map_or_else(String::new, |ext| {
            let (file, line) = line_of(unit, ext.name.lo);
            format!("@{file}:{line}")
        })
    };
    let routes: Vec<String> = wr
        .routes(id)
        .iter()
        .map(|rt| {
            let mut target = format!("{}{}", name(Some(rt.found)), at(rt.found));
            let steps = ast.qual_steps(rt);
            if steps.iter().any(|step| matches!(step, QualStep::AnonRecord(_))) {
                let kinds = steps
                    .iter()
                    .map(|step| match step {
                        QualStep::Udir(_) => "udir",
                        QualStep::Inline(_) => "inline",
                        QualStep::AnonRecord(_) => "anon",
                    })
                    .collect::<Vec<_>>();
                write!(target, " steps={}", kinds.join(">")).unwrap();
            }
            target
        })
        .collect();
    let def: Vec<String> = wr
        .whole_definition_set(id)
        .map(|set| set.unwrap().decls.iter().map(|f| name(Some(f.found))).collect())
        .unwrap_or_default();
    let sel: String =
        wr.routes(id).iter().map(|rt| if wr.route_selected(id, rt) { '*' } else { '.' }).collect();
    let only = wr.def_only_routes(id).map_or_else(String::new, |set| {
        let ambiguous = if set.complete && set.ambiguous { " complete-ambiguous" } else { "" };
        format!(" only={}/{}{ambiguous}", set.site.name(), set.object_dependent_base.name())
    });
    format!(
        "dep={} routes={:?}{routes:?} sel={sel} def={def:?} found={} entity={} udir={}{only}",
        r.flags & REF_DEPENDENT != 0,
        wr.route_state(id),
        name(r.found),
        name(r.entity),
        name(wr.using_directive(id).and_then(|d| ast.using_target(d)))
    )
}

/// `Case::whole`: every `Mixed` block of every part becomes `AllMovers` with no run and
/// no `stay_not_honoured` refusal (a mixed root renamed whole, a broken basis).
fn rename_mixed_whole(root_part: &mut BasisRoot, parts: &mut BTreeMap<Digest, Vec<u8>>) {
    for slot in &mut root_part.files {
        let mut part = FileBasisPart::from_bytes(&parts[&slot.part]).unwrap();
        if !part.blocks.iter().any(|b| b.disposition == BlockDisposition::Mixed) {
            continue;
        }
        for b in &mut part.blocks {
            if b.disposition == BlockDisposition::Mixed {
                b.disposition = BlockDisposition::AllMovers;
                b.runs.clear();
                b.refusals.retain(|r| r.kind != BlockRefusalKind::StayNotHonoured);
            }
        }
        let bytes = part.to_bytes();
        slot.part = content_digest(&bytes);
        parts.insert(slot.part, bytes);
    }
}

/// The fold's block refusals, as (file base name, kind), in file then block order.
fn refusals_of(parts: &BTreeMap<Vec<u8>, FileBasisPart>) -> Vec<(String, BlockRefusalKind)> {
    let mut out = Vec::new();
    for (file, part) in parts {
        let base = String::from_utf8_lossy(file).rsplit('/').next().unwrap_or("").to_owned();
        for b in &part.blocks {
            out.extend(b.refusals.iter().map(|r| (base.clone(), r.kind)));
        }
    }
    out
}

/// Folds the case (round 0) and runs K1 on every main file (round 1).
fn run(c: &Case<'_>) -> Vec<Seen> {
    run_with_judge_sites(c, false)
}

fn run_with_judge_sites(c: &Case<'_>, collect_judge_sites: bool) -> Vec<Seen> {
    run_with_arguments(c, collect_judge_sites, &[])
}

/// [`run_with_judge_sites`], where only the parse of round 1 has `arguments`. The fold
/// accepts no unit with an error, so a test of one brings the error in here.
fn run_with_arguments(c: &Case<'_>, collect_judge_sites: bool, arguments: &[&str]) -> Vec<Seen> {
    run_planned(c, collect_judge_sites, arguments, false)
}

/// [`run_with_arguments`]; with `physical_only` on the first plan of the judged search, which no
/// lookup holds back.
fn run_planned(
    c: &Case<'_>,
    collect_judge_sites: bool,
    arguments: &[&str],
    physical_only: bool,
) -> Vec<Seen> {
    let file_pairs: Vec<(&str, &[u8])> = c.files.iter().map(|&(k, v)| (k, v.as_bytes())).collect();
    let tree_parent = case_scratch::Scratch::from_root(common::work_root, "fixture-tree").unwrap();
    let tree = Tree::new(&tree_parent, c.name, &file_pairs).unwrap();
    let root = tree.root().to_string_lossy().into_owned();
    let ownership = Ownership {
        owned: vec![root.as_bytes().to_vec()],
        readonly: c.readonly.map(|d| vec![format!("{root}/{d}").into_bytes()]).unwrap_or_default(),
    };
    let from = c.from.to_owned();
    let plants: Vec<(String, String)> =
        c.plants.iter().map(|&(n, s)| (n.to_owned(), s.to_owned())).collect();
    let decline: Vec<String> = c.decline.iter().map(|&d| d.to_owned()).collect();
    let inc = format!("-I{root}");
    let observers: Vec<_> = c.mains.iter().map(|m| tree.observer(m, "c++20", &[&inc])).collect();
    let policy = Policy::parse(c.policy).unwrap();

    let mut store = TestStore::default();
    let r0 = observers
        .iter()
        .map(|obs| (obs.id, survey_fixture_observer(obs, &ownership, &from, &mut store)))
        .collect();
    let mem_files = TestFiles(
        c.files
            .iter()
            .map(|&(k, v)| (format!("{root}/{k}").into_bytes(), v.as_bytes().to_vec()))
            .collect(),
    );
    let mut opts = FoldOptions::new(rule_from(&from), ownership.clone(), c.wraps);
    opts.policy = policy;
    opts.physical_only = physical_only;
    let folded = fold(&TestShards(r0), &store, &mem_files, &mut opts).unwrap();
    let fold_refusals = refusals_of(&folded.file_parts);
    let mut root_part = folded.basis.clone();
    let mut parts = folded.parts_bytes.clone();
    if let Some(patch) = c.patch_a {
        let abs_a = format!("{root}/a.cpp").into_bytes();
        let slot = root_part.files.iter_mut().find(|r| r.file == abs_a).expect("a.cpp has a part");
        let mut part = FileBasisPart::from_bytes(&parts[&slot.part]).unwrap();
        patch(&mut part);
        let bytes = part.to_bytes();
        slot.part = content_digest(&bytes);
        parts.insert(slot.part, bytes);
    }
    if c.whole {
        rename_mixed_whole(&mut root_part, &mut parts);
    }
    let basis = std::sync::Arc::new((root_part, parts));
    let fixture = std::sync::Arc::new((tree, tree_parent));

    let mut out = Vec::new();
    let arguments = [&[inc.as_str()], arguments].concat();
    for main in c.mains {
        let obs_c = fixture.0.observer(main, "c++20", &arguments);
        let own_c = ownership.clone();
        let basis_c = basis.clone();
        let from_c = from.clone();
        let plants_c = plants.clone();
        let decline_c = decline.clone();
        let (_, seen) = std::thread::Builder::new()
            .stack_size(slip_digest::STACK_SIZE)
            .spawn(move || {
                let mut opts = ParseOptions::default();
                opts.pp_record = true;
                opts.odr_uses = true;
                opts.written = true;
                slip_kiln::parse_observer_with(&obs_c, Phase::Map, 1, opts, |unit| {
                    observe(
                        unit,
                        &own_c,
                        &basis_c,
                        &rule_from(&from_c),
                        &plants_c,
                        &decline_c,
                        collect_judge_sites,
                    )
                })
            })
            .unwrap()
            .join()
            .unwrap()
            .unwrap();
        out.push(Seen {
            _fixture: Some(fixture.clone()),
            fold_refusals: fold_refusals.clone(),
            ..seen.expect("the unit parsed")
        });
    }
    out
}

fn survey_fixture_observer(
    observer: &Observer,
    ownership: &Ownership,
    from: &str,
    store: &mut TestStore,
) -> Vec<u8> {
    let observer = observer.clone();
    let ownership = ownership.clone();
    let rule = rule_from(from);
    let (mut shard, facts) = std::thread::Builder::new()
        .stack_size(slip_digest::STACK_SIZE)
        .spawn(move || {
            let mut opts = ParseOptions::default();
            opts.pp_record = true;
            opts.odr_uses = true;
            opts.written = true;
            slip_kiln::parse_observer_with(&observer, Phase::Map, 0, opts, |unit| {
                let sp = |f: FileId| unit.real_path(f).map_or_else(Vec::new, <[u8]>::to_vec);
                extract_facts(unit, &rule, &ownership, &sp)
            })
        })
        .unwrap()
        .join()
        .unwrap()
        .unwrap();
    shard.facts = Some(publish_facts(&facts.unwrap().unwrap(), store).unwrap());
    shard.to_bytes()
}

fn one(name: &str, files: &[(&str, &str)], readonly: Option<&str>, policy: &str) -> Seen {
    one_as(name, files, readonly, policy, false)
}

/// [`one`] on the basis patched to rename every mixed root whole (`Case::whole`).
fn one_whole(name: &str, files: &[(&str, &str)], readonly: Option<&str>, policy: &str) -> Seen {
    one_as(name, files, readonly, policy, true)
}

fn one_as(
    name: &str,
    files: &[(&str, &str)],
    readonly: Option<&str>,
    policy: &str,
    whole: bool,
) -> Seen {
    let main = files[files.len() - 1].0;
    run(&Case {
        name,
        files,
        readonly,
        policy,
        mains: &[main],
        patch_a: None,
        from: "legacy",
        plants: &[],
        wraps: Wraps::Wired,
        whole,
        decline: &[],
    })
    .pop()
    .unwrap()
}

/// Runs the case on several observers with the default rule.
fn many(
    name: &str,
    files: &[(&str, &str)],
    readonly: Option<&str>,
    policy: &str,
    mains: &[&str],
) -> Vec<Seen> {
    many_as(name, files, readonly, policy, mains, false)
}

/// [`many`] on the basis patched to rename every mixed root whole (`Case::whole`).
fn many_whole(
    name: &str,
    files: &[(&str, &str)],
    readonly: Option<&str>,
    policy: &str,
    mains: &[&str],
) -> Vec<Seen> {
    many_as(name, files, readonly, policy, mains, true)
}

fn many_as(
    name: &str,
    files: &[(&str, &str)],
    readonly: Option<&str>,
    policy: &str,
    mains: &[&str],
    whole: bool,
) -> Vec<Seen> {
    run(&Case {
        name,
        files,
        readonly,
        policy,
        mains,
        patch_a: None,
        from: "legacy",
        plants: &[],
        wraps: Wraps::Wired,
        whole,
        decline: &[],
    })
}

/// The contest tally over observers.
fn tally(seen: &[Seen]) -> ContestTally {
    let mut t = ContestTally::default();
    for s in seen {
        t.add(&s.sites);
        t.add_body(&s.body_sites);
        t.add_round(s.refused, &s.refused_roots, &s.refused_nested);
        t.add_waived(s.counters.get("m4.rq.unplanned_waived").copied().unwrap_or(0));
    }
    t
}

fn site_dump(s: &Seen) -> String {
    let mut out = String::new();
    for x in &s.sites {
        let path = String::from_utf8_lossy(&x.path);
        let _ = writeln!(
            out,
            "  {}:{}..{} {} breaks_h={}",
            path.rsplit('/').next().unwrap_or(""),
            x.lo,
            x.hi,
            x.proposal,
            x.found_breaks_h
        );
    }
    out
}

/// Every observer's rows and sites.
fn dumps(seen: &[Seen]) -> String {
    seen.iter().fold(String::new(), |mut out, s| {
        let _ = write!(out, "{}{}", dump(s), site_dump(s));
        out
    })
}

fn dump(s: &Seen) -> String {
    let mut out = String::new();
    for r in &s.rows {
        let _ = writeln!(
            out,
            "  {}:{} `{}` role={} class={:?} p0={}{} view={} {}",
            r.file,
            r.line,
            r.text,
            r.role,
            r.class,
            r.proposal_text,
            r.unseen.map_or_else(String::new, |c| format!(" ({c})")),
            r.view,
            r.facts
        );
    }
    out
}

// ---------------------------------------------------------------------------
// The world (§11.2)

#[test]
fn rq_world_all_movers_block() {
    let s = one(
        "rq-all-movers",
        &[(
            "a.cpp",
            "namespace legacy {\nint f() { return 1; }\nstruct C { int m; };\nint k();\nint j() { struct L { int z; }; return 0; }\n}\nint g() { return legacy::f(); }\nint legacy::k() { return 2; }\n",
        )],
        None,
        "",
    );
    assert_eq!(s.side("legacy", 1), Side::M);
    assert_eq!(s.side("legacy::f()", 2), Side::M);
    assert_eq!(s.side("legacy::C", 3), Side::M);
    assert_eq!(s.side("legacy::C::m", 3), Side::M, "a member takes its class's opening");
    assert_eq!(s.side("g()", 7), Side::Out);
    assert_eq!(s.side("legacy::k()", 4), Side::M);
    // A qualified definition outside every opening is in none: Out.
    assert_eq!(s.side("legacy::k()", 8), Side::Out);
    // A local class takes its function's opening.
    assert!(
        s.decls.iter().any(|d| d.line == 5 && d.name.ends_with("L::z") && d.side == Side::M),
        "{:#?}",
        s.decls
    );
    assert!(s.h_violations.is_empty(), "{:?}", s.h_violations);
    assert_eq!(s.counters["m4.rq.h_violation"], 0);
    assert!(s.census.is_ok(), "{:?}", s.census);
}

#[test]
fn rq_world_mixed_run_unwired_is_m() {
    // A mixed block renamed whole (the plan main had before WP-300, here a patched
    // basis, `Case::whole`): π of the stayer is M, read from the plan's `replace` at
    // the opening, not from the stay set (RQ-1); the stay set says S, and that break
    // of H is reported.
    let s = one_whole(
        "rq-mixed-unwired",
        &[("a.cpp", "namespace legacy {\nint s() { return 1; }\nint m() { return 2; }\n}\n")],
        None,
        "stay legacy::s()\n",
    );
    assert_eq!(s.side("legacy::s()", 2), Side::M, "π is the plan's, not the stay set's");
    assert_eq!(s.side("legacy::m()", 3), Side::M);
    assert_eq!(s.h_violations, vec!["legacy::s()".to_owned()]);
}

/// WP-300 (194r §2.4): the same block folded `Wired` is renamed with the plain wrap
/// of its run: π reads the root's segments, so the stayer in the run is `S`, the
/// movers around it `M`, and H holds.
#[test]
fn rq_world_mixed_run_wrapped_is_s() {
    let s = one(
        "rq-mixed-wrapped",
        &[(
            "a.cpp",
            "namespace legacy {\nint m0() { return 0; }\nint s() { return 1; }\nint m() { return 2; }\n}\n",
        )],
        None,
        "stay legacy::s()\n",
    );
    assert_eq!(s.side("legacy::m0()", 2), Side::M, "{:#?}", s.decls);
    assert_eq!(s.side("legacy::s()", 3), Side::S, "{:#?}", s.decls);
    assert_eq!(s.side("legacy::m()", 4), Side::M, "{:#?}", s.decls);
    assert!(s.h_violations.is_empty(), "{:?}", s.h_violations);
    assert_eq!(s.counters["m4.rq.h_violation"], 0);
    assert!(s.census.is_ok(), "{:?}", s.census);
}

/// RQ-1 over a basis that renames a mixed root whole (`Case::whole`): the break of
/// H fails the map. Kills WP-300's M21 (the census passes an H break).
#[test]
fn rq_world_h_violation_fails_map() {
    let s = one_whole(
        "rq-h-fails",
        &[("a.cpp", "namespace legacy {\nint s() { return 1; }\nint m() { return 2; }\n}\n")],
        None,
        "stay legacy::s()\n",
    );
    assert_eq!(s.counters["m4.rq.h_violation"], 1);
    let err = s.census.unwrap_err();
    assert!(err.starts_with("h_violation: broken basis (RQ-1): legacy::s() (π m, σ s)"), "{err}");
    // An honest basis (every unit of the block moves) passes.
    let ok = one(
        "rq-h-ok",
        &[("a.cpp", "namespace legacy {\nint s() { return 1; }\nint m() { return 2; }\n}\n")],
        None,
        "",
    );
    assert!(ok.census.is_ok(), "{:?}", ok.census);
}

#[test]
fn rq_world_linkage_block_member() {
    // On a root renamed whole (`Case::whole`): folded `Wired`, the stayer in the
    // linkage block is in a barrier, in no run, and the root refuses (194r §2.3).
    let s = one_whole(
        "rq-linkage",
        &[(
            "a.cpp",
            "namespace legacy {\nextern \"C\" {\nint cf(int) { return 0; }\n}\nextern \"C++\" {\nint s() { return 1; }\n}\nint m() { return 2; }\n}\n",
        )],
        None,
        "stay legacy::s()\n",
    );
    assert_eq!(s.side("legacy::cf(int)", 3), Side::M, "a linkage block is transparent to π");
    assert_eq!(s.side("legacy::s()", 6), Side::M);
    assert_eq!(s.side("legacy::m()", 8), Side::M);
    // H looks inside linkage blocks too.
    assert_eq!(s.h_violations, vec!["legacy::s()".to_owned()]);
}

#[test]
fn rq_world_nested_opening() {
    // Two root openings: one renamed (its units move), one kept (all stay). Nested
    // openings take their root opening's side; a nested `legacy` is no root.
    let s = one(
        "rq-nested",
        &[(
            "a.cpp",
            "namespace legacy {\nnamespace sub {\nint f() { return 1; }\n}\nnamespace legacy {\nint g() { return 2; }\n}\n}\nnamespace legacy::sub {\nint k() { return 3; }\n}\nnamespace outer::legacy {\nint o() { return 4; }\n}\n",
        )],
        None,
        "stay legacy::sub::k()\n",
    );
    assert_eq!(s.side("legacy::sub::f()", 3), Side::M);
    assert_eq!(s.side("legacy::legacy::g()", 6), Side::M);
    assert_eq!(s.side("legacy::sub::k()", 10), Side::S, "the kept opening's member");
    assert_eq!(s.side("outer::legacy::o()", 13), Side::Out, "not under the root");
    assert!(s.h_violations.is_empty(), "{:?}", s.h_violations);
}

#[test]
fn rq_world_out_of_line_member_takes_its_opening() {
    // `195k-cxx/ol1_*`: an out-of-line member definition is a member of the opening
    // it is written in. The class's opening is renamed whole (`Case::whole`; it also
    // holds a mover); the definitions' opening holds only `C`'s units, which stay,
    // and is kept.
    let s = one_whole(
        "rq-ol1",
        &[(
            "a.cpp",
            "namespace legacy { struct C { int m() const; static int v; }; int x() { return 1; } }\nnamespace legacy { int C::m() const { return v; } int C::v = 4; }\nnamespace legacy { struct D { friend int hf(D) { return 0; } }; }\nnamespace legacy { struct E { friend int he(E) { return 0; } }; }\n",
        )],
        None,
        "stay legacy::C\nstay legacy::D\n",
    );
    assert_eq!(s.side("legacy::C", 1), Side::M);
    assert_eq!(s.side("legacy::C::m() const", 1), Side::M, "the in-class declaration");
    assert_eq!(s.side("legacy::C::m() const", 2), Side::S, "the definition takes its own opening");
    assert_eq!(s.side("legacy::C::v", 2), Side::S);
    // A hidden friend takes its carrier's opening (its semantic context is the
    // namespace, whose first opening is renamed).
    assert_eq!(s.side("legacy::hf(legacy::D)", 3), Side::S, "{:#?}", s.decls);
    assert_eq!(s.side("legacy::he(legacy::E)", 4), Side::M, "{:#?}", s.decls);
    // The break of H is the class whose opening is renamed.
    assert_eq!(s.h_violations, vec!["legacy::C".to_owned()]);
}

// ---------------------------------------------------------------------------
// Row classes (§11.3) and P0

#[test]
fn rq_row_class_local() {
    let s = one(
        "rq-class-l",
        &[(
            "a.cpp",
            "namespace legacy {\nenum class E { a };\nstruct C { int m; int get() { return m; } };\ntemplate <class T> T id(T p) { T x = p; return x; }\nint u = int(E::a);\n}\n",
        )],
        None,
        "",
    );
    let d = dump(&s);
    assert_eq!(s.row(3, "m").class, RowClass::L, "class member\n{d}");
    assert_eq!(s.row(4, "p").class, RowClass::L, "parameter\n{d}");
    assert_eq!(s.row(4, "x").class, RowClass::L, "block-scope variable\n{d}");
    assert!(
        s.rows.iter().filter(|r| r.line == 4 && r.text == "T").all(|r| r.class == RowClass::L),
        "template parameter\n{d}"
    );
    assert_eq!(s.row(5, "E::a").class, RowClass::L, "scoped enumerator\n{d}");
    assert_eq!(s.row(5, "E").class, RowClass::N, "the enumeration itself\n{d}");
}

#[test]
fn rq_row_class_read_only_or_uneditable() {
    let s = one(
        "rq-class-x",
        &[
            (
                "dep/dep.h",
                "namespace legacy {\ninline int d() { return 1; }\ninline int e() { return d(); }\n}\n#define DCALL legacy::d()\n",
            ),
            (
                "a.cpp",
                "#include \"dep/dep.h\"\n#define CALL legacy::d()\nint g() { return CALL; }\nint h() { return legacy::d(); }\nint k() { return DCALL; }\n",
            ),
        ],
        Some("dep"),
        "",
    );
    let d = dump(&s);
    let ro = s.rows.iter().find(|r| r.file == "dep.h" && r.line == 3).expect(&d);
    assert_eq!(ro.class, RowClass::X, "a row in a read-only file\n{d}");
    // A read-only macro's replacement list (`DCALL`): X.
    let ro_mac: Vec<&RowView> =
        s.rows.iter().filter(|r| r.line == 5 && r.file == "a.cpp").collect();
    assert!(
        !ro_mac.is_empty() && ro_mac.iter().all(|r| r.class == RowClass::X),
        "a read-only macro's row\n{d}"
    );
    // An owned macro's replacement list (`CALL`) is tier-2 text (WP-373): N,
    // the anchor with a site.
    let mac: Vec<&RowView> = s.rows.iter().filter(|r| r.line == 3 && r.file == "a.cpp").collect();
    assert!(!mac.is_empty() && mac.iter().all(|r| r.class == RowClass::N), "a macro's row\n{d}");
    assert!(mac.iter().any(|r| r.role == "expr" && r.site), "{d}");
    assert_eq!(s.row(4, "legacy::d").class, RowClass::N, "plain owned text\n{d}");
}

#[test]
fn rq_row_class_operator() {
    let s = one(
        "rq-class-o",
        &[(
            "a.cpp",
            "namespace legacy {\nstruct V {};\nV operator+(V, V);\nint operator\"\"_k(unsigned long long);\n}\nusing namespace legacy;\nV w = V{} + V{};\nint z = 1_k;\n",
        )],
        None,
        "",
    );
    let d = dump(&s);
    let ops: Vec<&RowView> =
        s.rows.iter().filter(|r| (r.line == 7 && r.text == "+") || r.line == 8).collect();
    assert!(ops.len() >= 2, "an operator and a literal suffix row\n{d}");
    for r in ops {
        assert_eq!(r.class, RowClass::O, "{r:?}\n{d}");
    }
}

#[test]
fn rq_row_class_adl() {
    let s = one(
        "rq-class-a",
        &[(
            "a.cpp",
            "namespace legacy {\nstruct T {};\nvoid f(T);\n}\nvoid g() { legacy::T t; f(t); }\ntemplate <class U> void h(U u) { f(u); }\ntemplate void h(legacy::T);\n",
        )],
        None,
        "",
    );
    let d = dump(&s);
    assert_eq!(s.row(5, "f").class, RowClass::A, "found by ADL\n{d}");
    assert_eq!(s.row(6, "f").class, RowClass::A, "a dependent call ADL resolves\n{d}");
}

#[test]
fn rq_row_class_declaring_tag() {
    // `struct S;` after S declares; its name is never qualified (RQ-5).
    let s = one(
        "rq-class-t",
        &[("a.cpp", "namespace legacy {\nstruct S { int v; };\nstruct S;\n}\n")],
        None,
        "",
    );
    let d = dump(&s);
    let r = s.row(3, "S");
    assert_eq!(r.role, "elaborated", "{d}");
    assert_eq!(r.class, RowClass::T, "{d}");
}

#[test]
#[ignore = "needs a Kiln record: ElaboratedUse rows are not readable outside kiln_ast (WP-248 handback)"]
fn rq_row_class_finds_moved_tag() {
    // `struct K* p2` finds K, every declaration of which is a moved elaborated use:
    // class T (design §2.3). Kiln records the row as role `type`; telling it from
    // `K* p2` needs Kiln's ElaboratedUse record of the use and of K's declarations.
    let s = one(
        "rq-class-t-found",
        &[("a.cpp", "namespace legacy {\nstruct K* p;\nstruct K* p2;\n}\n")],
        None,
        "",
    );
    let d = dump(&s);
    assert_eq!(s.row(3, "K").class, RowClass::T, "{d}");
}

#[test]
fn rq_row_class_declarative() {
    let s = one(
        "rq-class-d",
        &[(
            "a.cpp",
            "namespace legacy {\nint f();\nstruct B {};\nstruct F;\ntemplate <class T> struct Q {};\n}\nusing namespace legacy;\nusing legacy::f;\nnamespace L = legacy;\nint legacy::f() { return 0; }\nstruct D : legacy::B {};\ntemplate <> struct legacy::Q<int> {};\nstruct G { friend struct legacy::F; };\nnamespace legacy { struct H { friend struct F; }; }\n",
        )],
        None,
        "",
    );
    let d = dump(&s);
    for (line, text) in [
        (7, "legacy"),
        (8, "legacy::f"),
        (9, "legacy"),
        (10, "legacy::f"),
        (11, "legacy::B"),
        (12, "legacy::Q"),
        (13, "legacy::F"),
        (14, "F"),
    ] {
        let rows: Vec<&RowView> =
            s.rows.iter().filter(|r| r.line == line && r.text == text).collect();
        assert!(!rows.is_empty(), "no row `{text}` on line {line}\n{d}");
        assert!(
            rows.iter().any(|r| r.class == RowClass::D),
            "line {line} `{text}` has no class D row\n{d}"
        );
    }
}

#[test]
fn rq_row_class_named() {
    let s = one(
        "rq-class-n",
        &[(
            "a.cpp",
            "namespace legacy {\nstruct C {};\ntemplate <class T> struct Q {};\ntemplate <class T> concept K = true;\nint f() { return 0; }\nint g() { return f(); }\n}\nlegacy::C c;\nlegacy::Q<int> q;\ntemplate <legacy::K T> void h(T) {}\nint i = legacy::f();\n",
        )],
        None,
        "",
    );
    let d = dump(&s);
    let n = |line: u32, text: &str| {
        let r = s.row(line, text);
        assert_eq!(r.class, RowClass::N, "line {line} `{text}`\n{d}");
        r.proposal_text.clone()
    };
    // Moved code calling moved code unqualified: kept.
    assert_eq!(n(6, "f"), "keep");
    // Code outside the root naming a mover through the root's name: the root
    // is re-entered on the M side (RQ-15, `reroot`).
    assert_eq!(n(8, "legacy::C"), "reroot");
    assert_eq!(n(9, "legacy::Q"), "reroot");
    assert_eq!(n(10, "legacy::K"), "reroot");
    assert_eq!(n(11, "legacy::f"), "reroot");
}

#[test]
fn rq_row_class_c_linkage_found_decl_side() {
    // `195k-cxx/c1_pre`: an extern "C" function declared in the old root by a
    // read-only dependency, called unqualified from moved code. The found
    // declaration is the dependency's (S), the holder moves (M): P0 spells it toward
    // the S view. Since WP-234 the call holds `g` (σ S); the block also holds a
    // mover `m`; renamed whole (`Case::whole`, the plan before WP-300) `g` is placed
    // `M` all the same (an H break the census counts), which is the shape P0 judges.
    // Folded `Wired` (WP-300), `g` is in a run, `S`.
    let c1 = one_whole(
        "rq-c1",
        &[
            (
                "dep/dep.h",
                "namespace legacy { extern \"C\" { inline int cf(int) { return 0; } } }\n",
            ),
            (
                "a.cpp",
                "#include \"dep/dep.h\"\nint cf(long) { return 2; }\nnamespace legacy { int g() { return cf(1); } int m() { return 1; } }\nint main() { return legacy::g() + legacy::m(); }\n",
            ),
        ],
        Some("dep"),
        "",
    );
    let d = dump(&c1);
    assert_eq!(c1.side("legacy::g()", 3), Side::M, "{d}");
    assert_eq!(c1.h_violations, ["legacy::g()"], "{d}");
    let r = c1.row(3, "cf");
    assert_eq!(r.class, RowClass::N, "{d}");
    assert_eq!(r.proposal_text, "spell_s legacy", "{d}");
    // `c1b`: the same C entity is also declared by an owned block that moves, and
    // lookup finds that declaration (M): kept (`g`'s block holds a mover too, as
    // in `c1`). The entity (the dependency's first
    // declaration, S) would spell it (RQ-4). Renamed whole (`Case::whole`).
    let c1b = one_whole(
        "rq-c1b",
        &[
            ("dep/dep.h", "namespace legacy { extern \"C\" int cf(int); }\n"),
            (
                "a.cpp",
                "#include \"dep/dep.h\"\nnamespace legacy { extern \"C\" { inline int cf(int) { return 0; } } }\nint cf(long) { return 2; }\nnamespace legacy { int g() { return cf(1); } int m() { return 1; } }\nint main() { return legacy::g() + legacy::m(); }\n",
            ),
        ],
        Some("dep"),
        "",
    );
    let d = dump(&c1b);
    assert_eq!(c1b.side("legacy::g()", 4), Side::M, "{d}");
    // The same broken basis as `c1`: `g` is held (σ S) and renamed with its
    // block (π M). `rq_row_class_c_linkage_held_caller` pins both shapes without
    // the mover, in a basis the census accepts.
    assert_eq!(c1b.h_violations, ["legacy::g()"], "{d}");
    assert!(c1b.census.is_err(), "{d}");
    let r = c1b.row(4, "cf");
    assert_eq!(r.class, RowClass::N, "{d}");
    assert_eq!(r.proposal, Proposal::Keep, "{d}");
}

#[test]
fn rq_row_found_side_using_shadow() {
    // RQ-4 again: `legacy::x` finds the using-declaration's shadow in a moving
    // opening (M); its entity is `dep::x` (Out). Read from the found declaration,
    // the walk needs M after the root's name: `reroot` (after the move
    // `legacy::x` names nothing); read from the entity, it would keep a name
    // that dangles.
    let s = one(
        "rq-shadow",
        &[(
            "a.cpp",
            "namespace dep { inline int x() { return 1; } }\nnamespace legacy { using dep::x; }\nint y = legacy::x();\n",
        )],
        None,
        "",
    );
    let d = dump(&s);
    let r = s.row(3, "legacy::x");
    assert_eq!(r.class, RowClass::N, "{d}");
    assert_eq!(r.proposal_text, "reroot", "{d}");
}

#[test]
fn rq_survey_waives_unplanned_refusal_census_does_not() {
    // A member-level refusal inside a root that is renamed is a basis refusal
    // `plan_blocks` does not plan (`unplanned_refusal`, SF-B2; WP-194's). The census
    // leaves the block unclaimed (π = S, it is not applied), counts it and goes on;
    // the checked entry point fails as `plan_unit` does.
    fn member_macro_body(part: &mut FileBasisPart) {
        let b = &mut part.blocks[0];
        let lo = b.body_lo + 1;
        b.refusals = vec![BlockRefusal {
            lo,
            hi: lo + 1,
            kind: BlockRefusalKind::MacroBody,
            pins: Vec::new(),
        }];
    }
    let files = [(
        "a.cpp",
        "namespace legacy {\ninline int f() { return 1; }\ninline int g() { return 2; }\n}\nint u() { return legacy::f(); }\n",
    )];
    let s = run(&Case {
        name: "rq-unplanned",
        files: &files,
        readonly: None,
        policy: "",
        mains: &["a.cpp"],
        patch_a: Some(member_macro_body),
        from: "legacy",
        plants: &[],
        wraps: Wraps::Wired,
        whole: false,
        decline: &[],
    })
    .pop()
    .unwrap();
    assert_eq!(s.counters.get("m4.rq.unplanned_waived"), Some(&1), "{:?}", s.counters);
    assert_eq!(s.side("legacy::f()", 2), Side::S, "an unclaimed block is not applied");
    // H is not checked at an unclaimed opening (§11.2: only where the plan holds a
    // `replace` or a `keep`), though σ moves `f` and `g` and π keeps them (FR4).
    assert!(s.h_violations.is_empty(), "{:?}", s.h_violations);
    assert_eq!(s.counters["m4.rq.h_violation"], 0);
    let d = dump(&s);
    assert_eq!(s.row(5, "legacy::f").proposal, Proposal::Keep, "{d}");
    let err = s.census.unwrap_err();
    assert!(err.starts_with("unplanned_refusal: ") && err.contains("refuse(macro_body)"), "{err}");
    // Unpatched, nothing is waived.
    let clean = one("rq-unplanned-clean", &files, None, "");
    assert_eq!(clean.counters.get("m4.rq.unplanned_waived"), Some(&0));
    assert_eq!(clean.side("legacy::f()", 2), Side::M);
}

// ---------------------------------------------------------------------------
// Counters and the contest tally

#[test]
fn rq_counters_and_shared_header_tally() {
    let files = [
        (
            "shared.h",
            "#pragma once\nnamespace legacy {\ninline int f() { return 1; }\n}\ninline int u() { return legacy::f(); }\n",
        ),
        ("a.cpp", "#include \"shared.h\"\nint a() { return u(); }\n"),
        ("b.cpp", "#include \"shared.h\"\nint b() { return u(); }\n"),
    ];
    let seen = run(&Case {
        name: "rq-tally",
        files: &files,
        readonly: None,
        policy: "",
        mains: &["a.cpp", "b.cpp"],
        patch_a: None,
        from: "legacy",
        plants: &[],
        wraps: Wraps::Wired,
        whole: false,
        decline: &[],
    });
    let mut tally = ContestTally::default();
    for s in &seen {
        tally.add(&s.sites);
        // Every row is counted in exactly one class (RQ-2).
        let by_class: u64 =
            RowClass::ALL.iter().map(|c| s.counters[&format!("m4.rq.rows.{}", c.name())]).sum();
        assert_eq!(by_class, s.counters["m4.rq.rows"]);
        let by_p0: u64 =
            s.counters.iter().filter(|(k, _)| k.starts_with("m4.rq.p0.")).map(|(_, v)| *v).sum();
        assert_eq!(by_p0, s.counters["m4.rq.rows"]);
    }
    // `legacy::f` (and its qualifier) in shared.h is proposed at by both observers,
    // the same way.
    assert!(tally.shared() >= 1, "{tally:?}");
    assert_eq!(tally.contested(), 0, "{tally:?}");
    // A site two observers propose differently at is contested.
    let mut sites = seen[0].sites.clone();
    sites[0].proposal = "keep-but-different".to_owned();
    tally.add(&sites);
    assert_eq!(tally.contested(), 1, "{tally:?}");
}

// ---------------------------------------------------------------------------
// WP-248 FR1: rules whose order or source no test pinned.

/// F1: RQ-2 is first match in the order L, X, O, A. A local passed through a macro
/// argument is L, not X; an operator in a read-only file is X, not O. Variants: a
/// member operator is L, not O; an operator found by ADL is O, not A; an ADL call
/// in a read-only file is X, not A.
#[test]
fn rq_row_class_order_l_x_o() {
    let s = one(
        "rq-order",
        &[
            (
                "dep/dep.h",
                "namespace legacy {\nstruct V {};\ninline V operator+(V, V) { return {}; }\ninline V w() { return V{} + V{}; }\ninline int h(V) { return 0; }\n}\ninline int q() { return h(legacy::V{}); }\n",
            ),
            (
                "a.cpp",
                "#include \"dep/dep.h\"\n#define ID(x) (x)\nnamespace legacy {\ninline int k(int p) { return ID(p); }\nstruct W { W operator-(W) const { return {}; } };\ninline W n() { return W{} - W{}; }\nstruct U {};\ninline U operator*(U, U) { return {}; }\n}\ninline legacy::U z() { return legacy::U{} * legacy::U{}; }\ninline int y() { return h(legacy::V{}); }\n",
            ),
        ],
        Some("dep"),
        "",
    );
    let d = dump(&s);
    let at = |file: &str, line: u32, role: &str| -> Vec<RowClass> {
        s.rows
            .iter()
            .filter(|r| r.file == file && r.line == line && r.role == role)
            .map(|r| r.class)
            .collect()
    };
    // L before X: `p` in `ID(p)` is spelled in a macro argument.
    let p = at("a.cpp", 4, "expr");
    assert!(!p.is_empty() && p.iter().all(|&c| c == RowClass::L), "{d}");
    // X before O: the operator in the read-only header.
    let op = at("dep.h", 4, "operator");
    assert!(!op.is_empty() && op.iter().all(|&c| c == RowClass::X), "{d}");
    // L before O: a member operator is found in class scope.
    let member_op = at("a.cpp", 6, "operator");
    assert!(!member_op.is_empty() && member_op.iter().all(|&c| c == RowClass::L), "{d}");
    // O before A: a free operator found by argument-dependent lookup.
    let adl_op = at("a.cpp", 10, "operator");
    assert!(!adl_op.is_empty() && adl_op.iter().all(|&c| c == RowClass::O), "{d}");
    // X before A: an ADL call in the read-only header; the same call owned is A.
    assert_eq!(s.row(7, "h").class, RowClass::X, "{d}");
    assert_eq!(s.row(11, "h").class, RowClass::A, "{d}");
}

/// F2, then WP-300: an insertion claim in no renamed root's wrap segments fails
/// `World::build` (§11.2): π of that text is not read.
#[test]
fn rq_world_insertion_fails_build() {
    let s =
        one("rq-insert", &[("a.cpp", "namespace legacy {\nint f() { return 1; }\n}\n")], None, "");
    let e = s.insertion_build.expect_err("an insertion claim fails the world");
    assert!(e.contains("in no renamed root's segments"), "{e}");
}

/// F3: the holder's side in `side_text` is lexical (§11.1), except, since WP-305
/// (F2's null-move invariant), an out-of-line definition at file scope: its body's
/// unqualified lookup is in its entity's namespace (the definition is rerooted with
/// it), so the holder takes the entity's side. All moving here: an unqualified name
/// that finds a mover keeps (before WP-305, `Out`: `spell_m legacy`; with all
/// pinned, `spell_s` with nothing moving). Variants: an out-of-line member function,
/// and a lambda inside such a definition (a holder nested in a holder).
#[test]
fn rq_row_side_text_lexical_holder() {
    let s = one(
        "rq-holder",
        &[(
            "a.cpp",
            "namespace legacy {\nint f() { return 1; }\nint k();\nstruct C { int m(); };\n}\nint legacy::k() { return f(); }\nint legacy::C::m() { return f(); }\nint g() { return legacy::k() + [] { return 0; }(); }\nnamespace legacy {\nint j();\n}\nint legacy::j() { return [] { return f(); }(); }\n",
        )],
        None,
        "",
    );
    let d = dump(&s);
    for line in [6, 7, 12] {
        let r = s.row(line, "f");
        assert_eq!(r.class, RowClass::N, "line {line}: {d}");
        assert_eq!(r.proposal_text, "keep", "line {line}: {d}");
    }
}

/// RQ-14 (§11.3; design 195-Ka §3.2, proof `ns1`; flips WP-248's F4 pin): a row
/// naming a namespace proposes nothing (`Prefix`); P0 is read at the name's
/// anchor, whose π is its segment's. With `legacy` opened by a read-only
/// dependency (`D`, π `Out`) and by an owned mover (`g`), the shared header's
/// names are `keep` (`legacy::D`) and `reroot` (`legacy::g`, RQ-15) in both
/// include orders: no contest. Before RQ-14 the `legacy` qualifier took π of the
/// unit's first opening, so it was `keep` in one observer and `spell_m` in the
/// other. Control: with the dependency's opening owned, `D` moves too, still no
/// contest.
#[test]
fn rq_name_anchor_include_order() {
    let files = [
        ("dep/d.h", "#pragma once\nnamespace legacy { struct D {}; }\n"),
        ("own.h", "#pragma once\nnamespace legacy { inline int g() { return 1; } }\n"),
        ("s.h", "#pragma once\ninline int u() { legacy::D d; (void)d; return legacy::g(); }\n"),
        (
            "a.cpp",
            "#include \"dep/d.h\"\n#include \"own.h\"\n#include \"s.h\"\nint a() { return u(); }\n",
        ),
        (
            "b.cpp",
            "#include \"own.h\"\n#include \"dep/d.h\"\n#include \"s.h\"\nint b() { return u(); }\n",
        ),
    ];
    let seen_of = |name: &str, readonly: Option<&str>| {
        run(&Case {
            name,
            files: &files,
            readonly,
            policy: "",
            mains: &["a.cpp", "b.cpp"],
            patch_a: None,
            from: "legacy",
            plants: &[],
            wraps: Wraps::Wired,
            whole: false,
            decline: &[],
        })
    };
    for (name, readonly, d_wants) in
        [("rq-nsorder", Some("dep"), "keep"), ("rq-nsorder-owned", None, "reroot")]
    {
        let seen = seen_of(name, readonly);
        let d = dumps(&seen);
        for s in &seen {
            for r in s.rows.iter().filter(|r| r.file == "s.h" && r.text == "legacy") {
                assert_eq!(r.proposal, Proposal::Prefix, "{name}: {d}");
                assert!(!r.site, "{name}: {d}");
            }
            assert_eq!(s.row(2, "legacy::D").proposal_text, d_wants, "{name}: {d}");
            assert_eq!(s.row(2, "legacy::g").proposal_text, "reroot", "{name}: {d}");
        }
        let t = tally(&seen);
        assert_eq!(t.shared(), 2, "{name}: {t:?}\n{d}");
        assert_eq!(t.contested(), 0, "{name}: {t:?}\n{d}");
    }
}

/// F6: the LLVM `SmallString` shape. A stayer defined in a kept opening and
/// forward-declared in a renamed one breaks H at the forward declaration; which
/// redeclaration lookup finds at a use in a shared header depends on include order,
/// so observers' P0 differ there. The contest is counted as `contested_h`. Variant:
/// a plain class.
#[test]
fn rq_contest_from_h_violating_forward_decl() {
    for (name, def, fwd, use_) in [
        (
            "rq-fwd-contest",
            "template <unsigned N> struct S { char b[N]; };",
            "template <unsigned> struct S;",
            "S<4> x;",
        ),
        ("rq-fwd-contest-class", "struct S { char b[4]; };", "struct S;", "S x;"),
    ] {
        let s_h = format!("#pragma once\nnamespace legacy {{ {def} }}\n");
        let fwd_h =
            format!("#pragma once\nnamespace legacy {{ {fwd} inline int m() {{ return 1; }} }}\n");
        let use_h = format!(
            "#pragma once\nnamespace legacy {{ inline int t() {{ {use_} return sizeof x + m(); }} }}\n"
        );
        let files = [
            ("s.h", s_h.as_str()),
            ("fwd.h", fwd_h.as_str()),
            ("use.h", use_h.as_str()),
            (
                "a.cpp",
                "#include \"s.h\"\n#include \"fwd.h\"\n#include \"use.h\"\nint a() { return legacy::t(); }\n",
            ),
            (
                "b.cpp",
                "#include \"fwd.h\"\n#include \"s.h\"\n#include \"use.h\"\nint b() { return legacy::t(); }\n",
            ),
        ];
        let seen = run(&Case {
            name,
            files: &files,
            readonly: None,
            policy: "stay legacy::S\n",
            mains: &["a.cpp", "b.cpp"],
            patch_a: None,
            from: "legacy",
            plants: &[],
            wraps: Wraps::Wired,
            // `fwd.h`'s mixed root renamed whole: its `S` breaks H.
            whole: true,
            decline: &[],
        });
        let mut tally = ContestTally::default();
        for s in &seen {
            assert_eq!(s.h_violations, ["legacy::S"], "{name}: {}", dump(s));
            tally.add(&s.sites);
        }
        assert_eq!(tally.contested(), 1, "{name}: {tally:?}");
        assert_eq!(tally.contested_h(), 1, "{name}: {tally:?}");
    }
}

/// F8: `World::build` rejects a planted replacement at a macro-spelled name.
/// Rule M can move a body-written opening through a certified cut. The macro
/// argument still refuses as `macro_body`. Neither case edits the name token.
#[test]
fn rq_world_macro_opening_fails_closed() {
    for (name, text, f_line, tier1) in [
        (
            "rq-macro-spelled",
            "#define NSNAME legacy\nnamespace NSNAME {\ninline int f() { return 1; }\n}\nint u() { return legacy::f(); }\n",
            3,
            false,
        ),
        (
            "rq-macro-begin",
            "#define BEGIN_NS namespace legacy {\n#define END_NS }\nBEGIN_NS\ninline int f() { return 1; }\nEND_NS\nint u() { return legacy::f(); }\n",
            4,
            false,
        ),
        (
            "rq-macro-arg",
            "#define OPEN(N) namespace N {\nOPEN(legacy)\ninline int f() { return 1; }\n}\nint u() { return legacy::f(); }\n",
            3,
            true,
        ),
    ] {
        let s = one(name, &[("a.cpp", text)], None, "");
        let d = dump(&s);
        let (side, proposal, claims): (_, _, &[_]) = if tier1 {
            (Side::S, "keep", &[(Stance::Refuse, Reason::MacroBody)])
        } else {
            (Side::M, "reroot", &[])
        };
        assert_eq!(s.side("legacy::f()", f_line), side, "{name}: {d}");
        assert_eq!(s.row(f_line + 2, "legacy::f").proposal_text, proposal, "{name}: {d}");
        assert_eq!(s.macro_roots.len(), 1, "{name}: {:?}", s.macro_roots);
        let m = &s.macro_roots[0];
        assert_eq!(matches!(m.located, Located::At { .. }), tier1, "{name}: {m:?}");
        assert_eq!(m.claims, claims, "{name}: {m:?}");
        let e = m.planted.as_ref().expect_err("a planted replace fails the world");
        assert!(e.contains("renames no root opening"), "{name}: {e}");
    }
}

// ---------------------------------------------------------------------------
// Fix round 2: guards and rules over every site and input they claim

/// FR2 R1: every `replace` in the plan must rename a root opening at its tier-0
/// name token; `World::build` fails closed on any other, whatever the anchor. The
/// review's case: a `replace` at the macro invocation of a macro-spelled opening
/// name (`namespace NSNAME {`). A certified Rule M cut still moves the
/// declaration. F8 tests the body token. Variants: a written qualifier, a nested
/// opening's own name, part of the root's name token, a function's name. Control:
/// a second `replace` at the root's own name token is placed.
#[test]
fn rq_world_unplaced_replace_fails_closed() {
    let s = run(&Case {
        name: "rq-unplaced-inv",
        files: &[(
            "a.cpp",
            "#define NSNAME legacy\nnamespace NSNAME {\ninline int f() { return 1; }\n}\nint u() { return legacy::f(); }\n",
        )],
        readonly: None,
        policy: "",
        mains: &["a.cpp"],
        patch_a: None,
        from: "legacy",
        plants: &[("namespace NSNAME {", "NSNAME")],
        wraps: Wraps::Wired,
        whole: false,
        decline: &[],
    })
    .pop()
    .unwrap();
    assert_eq!(s.side("legacy::f()", 3), Side::M, "{}", dump(&s));
    let e = s.planted[0].as_ref().expect_err("a replace at the invocation fails the world");
    assert!(e.contains("renames no root opening"), "{e}");

    let s = run(&Case {
        name: "rq-unplaced-variants",
        files: &[(
            "a.cpp",
            "namespace legacy {\nnamespace inner { inline int f() { return 1; } }\n}\nint u() { return legacy::inner::f(); }\n",
        )],
        readonly: None,
        policy: "",
        mains: &["a.cpp"],
        patch_a: None,
        from: "legacy",
        plants: &[
            ("return legacy::inner", "legacy"),
            ("namespace inner", "inner"),
            ("namespace legacy {", "legac"),
            ("int u()", "u"),
            ("namespace legacy {", "legacy"),
        ],
        wraps: Wraps::Wired,
        whole: false,
        decline: &[],
    })
    .pop()
    .unwrap();
    assert_eq!(s.side("legacy::inner::f()", 2), Side::M, "{}", dump(&s));
    for (i, what) in ["a qualifier", "a nested opening", "part of the token", "a function"]
        .into_iter()
        .enumerate()
    {
        let e = s.planted[i].as_ref().expect_err(what);
        assert!(e.contains("renames no root opening"), "{what}: {e}");
    }
    assert!(s.planted[4].is_ok(), "the root's own token: {:?}", s.planted[4]);
}

/// FR2 R1 controls (review Q2): the `namespace` keyword from a macro with the name
/// a file token, and a nested opening whose inner name is macro-spelled, both
/// rename the root at a tier-0 name token: π is `M` and the world builds.
#[test]
fn rq_world_tier0_root_name_with_macros_nearby() {
    for (name, text, f, line) in [
        (
            "rq-kw-macro",
            "#define NAMESPACE namespace\nNAMESPACE legacy {\ninline int f() { return 1; }\n}\nint u() { return legacy::f(); }\n",
            "legacy::f()",
            3,
        ),
        (
            "rq-inner-macro",
            "#define IN inner\nnamespace legacy::IN {\ninline int f() { return 1; }\n}\nint u() { return legacy::inner::f(); }\n",
            "legacy::inner::f()",
            3,
        ),
    ] {
        let s = one(name, &[("a.cpp", text)], None, "");
        assert!(s.census.is_ok(), "{name}: {:?}", s.census);
        assert_eq!(s.side(f, line), Side::M, "{name}: {}", dump(&s));
        assert!(s.macro_roots.is_empty(), "{name}: {:?}", s.macro_roots);
    }
}

/// FR2 R2, then RQ-14 (§11.3; design 195-Ka §3.2): a kept owned opening (its
/// units all stay) and a renamed one in two include orders. Before RQ-14 the
/// shared header's `legacy` qualifier was `keep` in one observer and `spell_m` in
/// the other; now it is a `Prefix` with no site, the name's anchor `g` proposes
/// `reroot` (RQ-15) in both, and nothing is contested.
#[test]
fn rq_row_names_namespace_owned_kept_and_renamed() {
    let files = [
        ("kept.h", "#pragma once\nnamespace legacy { inline int k() { return 0; } }\n"),
        ("own.h", "#pragma once\nnamespace legacy { inline int g() { return 1; } }\n"),
        ("s.h", "#pragma once\ninline int u() { return legacy::g(); }\n"),
        (
            "a.cpp",
            "#include \"kept.h\"\n#include \"own.h\"\n#include \"s.h\"\nint a() { return u(); }\n",
        ),
        (
            "b.cpp",
            "#include \"own.h\"\n#include \"kept.h\"\n#include \"s.h\"\nint b() { return u(); }\n",
        ),
    ];
    let seen = many("rq-ns-owned-kept", &files, None, "stay legacy::k()\n", &["a.cpp", "b.cpp"]);
    let d = dumps(&seen);
    for s in &seen {
        assert_eq!(s.side("legacy::k()", 2), Side::S, "{d}");
        assert_eq!(s.side("legacy::g()", 2), Side::M, "{d}");
        assert!(s.h_violations.is_empty(), "{d}");
    }
    for s in &seen {
        assert_eq!(s.row(2, "legacy").proposal, Proposal::Prefix, "{d}");
        assert_eq!(s.row(2, "legacy::g").proposal_text, "reroot", "{d}");
    }
    let t = tally(&seen);
    assert_eq!(t.shared(), 1, "{d}");
    assert_eq!(t.contested(), 0, "{d}");
}

/// FR2 R3: `contested_h` counts a contested site where some observer's found
/// declaration breaks H; it does not establish that the contest comes from the
/// break. `f(1)` in a shared header: b sees only the owned `f(long)` (keep), c the
/// dependency's `f(int)` (`spell_s`): contested, no H break. a also finds `f(int)`,
/// through its redeclaration in a renamed opening (π M, σ S), and says keep like
/// b: the b/c contest is now counted `contested_h` too.
#[test]
fn rq_contested_h_is_any_observer() {
    let files = [
        ("dep/d.h", "#pragma once\nnamespace legacy { inline int f(int) { return 0; } }\n"),
        ("fwd.h", "#pragma once\nnamespace legacy { int f(int); inline int mm() { return 1; } }\n"),
        ("own.h", "#pragma once\nnamespace legacy { inline int f(long) { return 1; } }\n"),
        ("use.h", "#pragma once\nnamespace legacy { inline int t() { return f(1); } }\n"),
        (
            "a.cpp",
            "#include \"dep/d.h\"\n#include \"fwd.h\"\n#include \"own.h\"\n#include \"use.h\"\nint a() { return legacy::t(); }\n",
        ),
        ("b.cpp", "#include \"own.h\"\n#include \"use.h\"\nint b() { return legacy::t(); }\n"),
        (
            "c.cpp",
            "#include \"dep/d.h\"\n#include \"own.h\"\n#include \"use.h\"\nint c() { return legacy::t(); }\n",
        ),
    ];
    let seen = many("rq-ch-bc", &files, Some("dep"), "", &["b.cpp", "c.cpp"]);
    let d = dumps(&seen);
    let t = tally(&seen);
    assert_eq!((t.contested(), t.contested_h()), (1, 0), "{d}");
    // a's break of H needs `fwd.h`'s mixed root renamed whole (`Case::whole`).
    let seen = many_whole("rq-ch-abc", &files, Some("dep"), "", &["a.cpp", "b.cpp", "c.cpp"]);
    let d = dumps(&seen);
    assert!(!seen[0].h_violations.is_empty(), "a breaks H: {d}");
    let t = tally(&seen);
    assert_eq!((t.contested(), t.contested_h()), (1, 1), "{d}");
    // FR3: the tally does not depend on the order observers are fed in (§11.3).
    for order in [[2, 1, 0], [1, 0, 2], [2, 0, 1]] {
        let mut t = ContestTally::default();
        for i in order {
            t.add(&seen[i].sites);
        }
        assert_eq!((t.shared(), t.contested(), t.contested_h()), t_ref(&seen), "{order:?}: {d}");
    }
}

/// The tally's three counts in the observers' own order.
fn t_ref(seen: &[Seen]) -> (u64, u64, u64) {
    let t = tally(seen);
    (t.shared(), t.contested(), t.contested_h())
}

/// FR2 R4 (M17), then design 253r2 §8: `::f` starts at the global namespace
/// (`Out`), whatever the holder is. A global using-directive makes `::f` find
/// `legacy::f` (M) from inside a moving opening; its `Qualified` route (Kiln
/// WP-4142 K-b, `30462365c`) has the directive as a step: `need(Out)` holds,
/// the directive denotes `S` as written, and `f` needs `M`: dead, spelled
/// directly, `spell_m legacy` (FR1: `unseen`). Variant: `::legacy::f` starts at
/// `Out`, enters the root by its name and needs `M`: `reroot`. (WP-305: the
/// directive is written in a macro body, which U1 keeps, so the per-use walk is
/// what this checks; a plain one is retargeted, `rq_route_global_qualifier_through_directive`.)
#[test]
fn rq_side_text_global_qualifier() {
    let s = one(
        "rq-global-qual",
        &[(
            "a.cpp",
            "#define UL using namespace legacy;\nnamespace legacy { inline int f() { return 1; } }\nUL\nnamespace legacy { inline int g() { return ::f() + ::legacy::f(); } }\n",
        )],
        None,
        "",
    );
    let d = dump(&s);
    assert!(s.row(4, "::f").facts.ends_with("udir=legacy"), "{d}");
    assert_eq!(s.row(4, "::f").proposal_text, "spell_m legacy", "{d}");
    assert_eq!(s.row(4, "::legacy::f").proposal_text, "reroot", "{d}");
}

/// FR2 R4 (M18): class L reads the found declaration before the entity: a
/// block-scope using-declaration's shadow is what `f` finds, bound in a block
/// scope, so the row is L though its entity is a namespace member.
#[test]
fn rq_row_class_l_found_before_entity() {
    let s = one(
        "rq-l-found",
        &[(
            "a.cpp",
            "namespace legacy { inline int f() { return 1; } }\nint g() { using legacy::f; return f(); }\n",
        )],
        None,
        "",
    );
    assert_eq!(s.row(2, "f").class, RowClass::L, "{}", dump(&s));
}

/// FR2 R4 (M19): P0 keeps when the found side is `Out`, before `side_text` is
/// asked: a global function called from a moving opening, unqualified or `::`.
#[test]
fn rq_p0_out_found_keeps() {
    let s = one(
        "rq-out-keeps",
        &[("a.cpp", "int gf();\nnamespace legacy { inline int h() { return gf() + ::gf(); } }\n")],
        None,
        "",
    );
    let d = dump(&s);
    assert_eq!(s.row(2, "gf").proposal_text, "keep", "{d}");
    assert_eq!(s.row(2, "::gf").proposal_text, "keep", "{d}");
}

/// FR2 R4 (M27): `found_breaks_h` is per found declaration (its π differs from
/// its σ), not per unit. In the F6 shape the observer whose lookup finds the
/// definition (π S = σ) is not flagged; the one that finds the forward
/// declaration in the renamed opening (π M) is. Variant: a found using-shadow in a
/// moving opening is no member H checks and is not flagged.
#[test]
fn rq_found_breaks_h_per_observer() {
    let files = [
        ("s.h", "#pragma once\nnamespace legacy { struct S { char b[4]; }; }\n"),
        ("fwd.h", "#pragma once\nnamespace legacy { struct S; inline int m() { return 1; } }\n"),
        (
            "use.h",
            "#pragma once\nnamespace legacy { inline int t() { S x; return sizeof x + m(); } }\n",
        ),
        (
            "a.cpp",
            "#include \"s.h\"\n#include \"fwd.h\"\n#include \"use.h\"\nint a() { return legacy::t(); }\n",
        ),
        (
            "b.cpp",
            "#include \"fwd.h\"\n#include \"s.h\"\n#include \"use.h\"\nint b() { return legacy::t(); }\n",
        ),
    ];
    // `fwd.h`'s mixed root renamed whole (`Case::whole`): π M for the forward
    // declaration.
    let seen = many_whole("rq-breaks-h-obs", &files, None, "stay legacy::S\n", &["a.cpp", "b.cpp"]);
    let d = dumps(&seen);
    // The `S` of `S x;` in use.h.
    let flags: Vec<bool> = seen
        .iter()
        .flat_map(|s| s.sites.iter())
        .filter(|x| String::from_utf8_lossy(&x.path).ends_with("use.h") && x.lo == 49)
        .map(|x| x.found_breaks_h)
        .collect();
    assert_eq!(flags.len(), 2, "{d}");
    assert_eq!(flags.iter().filter(|&&f| f).count(), 1, "{flags:?}\n{d}");

    let s = one(
        "rq-breaks-h-shadow",
        &[
            ("s.h", "#pragma once\nnamespace legacy { struct S { char b[4]; }; }\n"),
            (
                "fwd.h",
                "#pragma once\nnamespace legacy { struct S; inline int m() { return 1; } }\n",
            ),
            (
                "sh.h",
                "#pragma once\nnamespace legacy { namespace inner { using legacy::S; } inline int m2() { return 2; } }\n",
            ),
            (
                "a.cpp",
                "#include \"s.h\"\n#include \"fwd.h\"\n#include \"sh.h\"\nint a() { legacy::inner::S y; return sizeof y; }\n",
            ),
        ],
        None,
        "stay legacy::S\n",
    );
    let d = format!("{}{}", dump(&s), site_dump(&s));
    let r = s.row(4, "legacy::inner::S");
    assert_eq!(r.class, RowClass::N, "{d}");
    let site = s
        .sites
        .iter()
        .find(|x| {
            x.proposal == r.proposal_text && String::from_utf8_lossy(&x.path).ends_with("a.cpp")
        })
        .expect("the row's site");
    assert!(!site.found_breaks_h, "{d}");
}

/// FR2 R4 (M28), then RQ-15: the walk enters the root by its name whether the
/// leader is the root or a namespace above it, as with the two-component rule
/// `outer::legacy ⇒ outer::acme` (§2.5): `outer::legacy::f`, `legacy::f` and
/// `::outer::legacy::f` from a moving opening all `reroot`.
#[test]
fn rq_side_text_two_component_rule() {
    let s = run(&Case {
        name: "rq-two-comp",
        files: &[(
            "a.cpp",
            "namespace outer::legacy {\ninline int f() { return 1; }\n}\nnamespace outer::legacy {\ninline int g() { return outer::legacy::f() + legacy::f() + ::outer::legacy::f(); }\n}\nint u() { return outer::legacy::g(); }\n",
        )],
        readonly: None,
        policy: "",
        mains: &["a.cpp"],
        patch_a: None,
        from: "outer::legacy",
        plants: &[],
        wraps: Wraps::Wired,
        whole: false,
        decline: &[],
    })
    .pop()
    .unwrap();
    let d = dump(&s);
    assert_eq!(s.side("outer::legacy::f()", 2), Side::M, "{d}");
    for text in ["outer::legacy::f", "legacy::f", "::outer::legacy::f"] {
        assert_eq!(s.row(5, text).proposal_text, "reroot", "{text}: {d}");
    }
}

/// FR2 R4 (M25): a generated, read-only file is not owned: its rows are class X (§11.3).
#[test]
fn rq_row_class_read_only_file() {
    let s = run(&Case {
        name: "rq-read-only",
        files: &[
            ("gen/g.h", "#pragma once\ninline int q() { return legacy::f(); }\n"),
            (
                "a.cpp",
                "namespace legacy {\ninline int f() { return 1; }\n}\n#include \"gen/g.h\"\nint u() { return q(); }\n",
            ),
        ],
        readonly: Some("gen"),
        policy: "",
        mains: &["a.cpp"],
        patch_a: None,
        from: "legacy",
        plants: &[],
        wraps: Wraps::Wired,
        whole: false,
        decline: &[],
    })
    .pop()
    .unwrap();
    let d = dump(&s);
    let r = s.row(2, "legacy::f");
    assert_eq!(r.file, "g.h", "{d}");
    assert_eq!(r.class, RowClass::X, "{d}");
}

/// A case on `a.cpp` alone (or the last file as the main one), rule `from`, with
/// planted claims.
fn case(name: &str, files: &[(&str, &str)], from: &str, plants: &[(&str, &str)]) -> Seen {
    let main = files[files.len() - 1].0;
    run(&Case {
        name,
        files,
        readonly: None,
        policy: "",
        mains: &[main],
        patch_a: None,
        from,
        plants,
        wraps: Wraps::Wired,
        whole: false,
        decline: &[],
    })
    .pop()
    .unwrap()
}

/// FR3 F2: a spell's view is defined only when one namespace holds every found
/// declaration (§11.3); no order of the found set picks one. A parenthesized
/// dependent call (a closed set, no ADL: class N) whose set holds `legacy::a::f(int)`
/// and `legacy::b::f(long)` is `ViewSplit`, whichever namespace is declared
/// first: clang 19 binds `w<int>` to `legacy::a::f(int)`, and a spell toward
/// `legacy::b` would bind `f(long)` (review-248 c, `cxx/view.cpp`). The
/// directives are written in a macro body: U1 (WP-305) keeps them, so P0 walks
/// them as written (plain ones, all moving, are retargeted and `f` keeps).
#[test]
fn rq_spell_view_split_across_namespaces() {
    for (name, first, second) in [
        (
            "rq-view-split-ab",
            "a { inline int f(int) { return 1; } }",
            "b { inline int f(long) { return 2; } }",
        ),
        (
            "rq-view-split-ba",
            "b { inline int f(long) { return 2; } }",
            "a { inline int f(int) { return 1; } }",
        ),
    ] {
        let text = format!(
            "namespace legacy::{first}\nnamespace legacy::{second}\n#define UAB using namespace legacy::a; using namespace legacy::b;\nUAB\ntemplate <class T> int w(T x) {{ return (f)(x); }}\nint u() {{ return w(1); }}\n"
        );
        let s = case(name, &[("a.cpp", &text)], "legacy", &[]);
        let d = dump(&s);
        let r = s.row(5, "f");
        assert_eq!(r.class, RowClass::N, "{name}: {d}");
        assert!(
            r.facts.contains("legacy::a::f(int)") && r.facts.contains("legacy::b::f(long)"),
            "{name}: {d}"
        );
        assert_eq!(r.proposal, Proposal::ViewSplit, "{name}: {d}");
        assert_eq!(r.proposal_text, "view_split", "{name}: {d}");
        assert_eq!(s.counters["m4.rq.view_split"], 1, "{name}: {d}");
    }
}

/// FR3 F2, the control: one namespace holds every found declaration, also when
/// they sit in two openings of it, so the view is that namespace (Kiln's
/// `enclosing_namespace`, a reopened namespace's first declaration). The
/// directives are in macro bodies (WP-305: kept, walked as written).
#[test]
fn rq_spell_view_one_namespace() {
    for (name, text) in [
        (
            "rq-view-one",
            "namespace legacy::a { inline int f(int) { return 1; } inline int f(long) { return 2; } }\nnamespace legacy::b { inline int g() { return 3; } }\n#define UAB using namespace legacy::a; using namespace legacy::b;\nUAB\ntemplate <class T> int w(T x) { return (f)(x); }\nint u() { return w(1); }\n",
        ),
        (
            "rq-view-one-reopened",
            "namespace legacy::a { inline int f(int) { return 1; } }\n#define UA using namespace legacy::a;\nnamespace legacy::a { inline int f(long) { return 2; } } UA\nnamespace legacy::b { inline int g() { return 3; } }\ntemplate <class T> int w(T x) { return (f)(x); }\nint u() { return w(1); }\n",
        ),
    ] {
        let s = case(name, &[("a.cpp", text)], "legacy", &[]);
        let d = dump(&s);
        let r = s.row(5, "f");
        assert_eq!(r.class, RowClass::N, "{name}: {d}");
        assert!(
            r.facts.contains("legacy::a::f(int)") && r.facts.contains("legacy::a::f(long)"),
            "{name}: {d}"
        );
        assert_eq!(r.proposal_text, "spell_m legacy::a", "{name}: {d}");
        assert_eq!(r.view, "legacy::a", "{name}: {d}");
        assert_eq!(s.counters["m4.rq.view_split"], 0, "{name}: {d}");
    }
}

/// FR3 F1 (N5): `Split` when the found declarations are on two sides. The
/// definition set of `legacy::f(t)` holds a read-only `legacy::f(int)` (S) and an
/// owned, renamed `legacy::f(long)` (M).
#[test]
fn rq_p0_split_two_sides() {
    let files = [
        ("dep/d.h", "#pragma once\nnamespace legacy { inline int f(int) { return 0; } }\n"),
        (
            "a.cpp",
            "#include \"dep/d.h\"\nnamespace legacy { inline int f(long) { return 1; } }\ntemplate <class T> int h(T t) { return legacy::f(t); }\nint x = h(1);\n",
        ),
    ];
    let s = one("rq-split", &files, Some("dep"), "");
    let d = dump(&s);
    assert_eq!(s.side("legacy::f(long)", 2), Side::M, "{d}");
    let r = s.row(3, "legacy::f");
    assert_eq!(r.class, RowClass::N, "{d}");
    assert!(r.facts.contains("legacy::f(int)") && r.facts.contains("legacy::f(long)"), "{d}");
    assert_eq!(r.proposal, Proposal::Split, "{d}");
    assert_eq!(r.proposal_text, "split", "{d}");
}

/// FR3 F1 (N1): class X reads the whole written name. A qualifier spelled by a
/// macro (`LG::f()`) makes the name's row X although `f` is file text. The
/// qualifier's own row is `LG`'s replacement list alone, tier-2 text (WP-373):
/// N, with no site of its own (it is no anchor).
#[test]
fn rq_row_class_x_macro_qualifier() {
    let s = case(
        "rq-x-macro-qualifier",
        &[(
            "a.cpp",
            "#define LG legacy\nnamespace legacy { inline int f() { return 1; } }\nint u() { return LG::f(); }\n",
        )],
        "legacy",
        &[],
    );
    let d = dump(&s);
    let on3: Vec<&RowView> = s.rows.iter().filter(|r| r.line == 3 && r.role != "redecl").collect();
    assert!(on3.iter().any(|r| r.role == "expr"), "{d}");
    assert!(on3.iter().any(|r| r.role == "nns"), "{d}");
    assert!(on3.iter().filter(|r| r.role == "expr").all(|r| r.class == RowClass::X), "{d}");
    assert!(
        on3.iter().filter(|r| r.role == "nns").all(|r| r.class == RowClass::N && !r.site),
        "{d}"
    );
    assert!(s.sites.is_empty(), "{d}\n{}", site_dump(&s));
}

/// FR3 F1 (N2): a member row that found nothing (a dependent `t.foo`) is local.
#[test]
fn rq_row_class_l_unresolved_member() {
    let s = case(
        "rq-l-unresolved-member",
        &[("a.cpp", "namespace legacy { template <class T> int f(T t) { return t.foo; } }\n")],
        "legacy",
        &[],
    );
    let d = dump(&s);
    let r = s.row(1, "foo");
    assert_eq!(r.role, "member", "{d}");
    assert!(r.facts.contains("found=- entity=-"), "{d}");
    assert_eq!(r.class, RowClass::L, "{d}");
}

/// FR3 F1 (N3): class A from the definition's found set alone. In a template no
/// specialization of which is instantiated, `f(u)` has no `SpecRef` row; its set
/// allows ADL.
#[test]
fn rq_row_class_a_definition_set_only() {
    let s = case(
        "rq-a-definition-set",
        &[(
            "a.cpp",
            "namespace legacy { struct T {}; void f(T); }\ntemplate <class U> void h(U u) { f(u); }\n",
        )],
        "legacy",
        &[],
    );
    let d = dump(&s);
    let r = s.row(2, "f");
    assert!(r.facts.starts_with("dep=true"), "{d}");
    assert_eq!(r.class, RowClass::A, "{d}");
}

/// FR3 F1 (M20): §11.2 rule 1 — a root opening is `M` if the plan holds a
/// `replace` at its name token, whatever else is there. A `keep` planted beside the
/// plan's `replace` leaves the opening renamed, so the world builds (read `keep`
/// first, the `replace` would be unplaced and fail it).
#[test]
fn rq_world_keep_beside_replace_is_m() {
    let s = case(
        "rq-keep-beside-replace",
        &[(
            "a.cpp",
            "namespace legacy {\ninline int f() { return 1; }\n}\nint u() { return legacy::f(); }\n",
        )],
        "legacy",
        &[("KEEP:namespace legacy {", "legacy")],
    );
    let d = dump(&s);
    assert_eq!(s.side("legacy::f()", 2), Side::M, "{d}");
    assert_eq!(s.planted.len(), 1);
    assert!(s.planted[0].is_ok(), "{:?}", s.planted[0]);
}

/// FR3 F3: the `c1`/`c1b` shapes without a mover, as `main` plans them since
/// WP-234. `c1`: the call to the dependency's `extern "C"` `cf` holds `g` (σ S),
/// so its opening is kept, `g` is `S` and the row keeps; the census holds. `c1b`:
/// lookup finds the owned `cf`, whose opening moves (M), from the held `g` (S):
/// spelled toward the M view; the census holds.
#[test]
fn rq_row_class_c_linkage_held_caller() {
    let c1 = one(
        "rq-c1-held",
        &[
            ("dep/dep.h", "namespace legacy { extern \"C\" int cf(int); }\n"),
            (
                "a.cpp",
                "#include \"dep/dep.h\"\nint cf(long) { return 2; }\nnamespace legacy { int g() { return cf(1); } }\nint main() { return legacy::g(); }\n",
            ),
        ],
        Some("dep"),
        "",
    );
    let d = dump(&c1);
    assert_eq!(c1.side("legacy::g()", 3), Side::S, "{d}");
    assert!(c1.h_violations.is_empty(), "{d}");
    assert!(c1.census.is_ok(), "{:?}\n{d}", c1.census);
    let r = c1.row(3, "cf");
    assert_eq!(r.class, RowClass::N, "{d}");
    assert_eq!(r.proposal_text, "keep", "{d}");

    let c1b = one(
        "rq-c1b-held",
        &[
            ("dep/dep.h", "namespace legacy { extern \"C\" int cf(int); }\n"),
            (
                "a.cpp",
                "#include \"dep/dep.h\"\nnamespace legacy { extern \"C\" { inline int cf(int) { return 0; } } }\nint cf(long) { return 2; }\nnamespace legacy { int g() { return cf(1); } }\nint main() { return legacy::g(); }\n",
            ),
        ],
        Some("dep"),
        "",
    );
    let d = dump(&c1b);
    assert_eq!(c1b.side("legacy::g()", 4), Side::S, "{d}");
    assert!(c1b.h_violations.is_empty(), "{d}");
    assert!(c1b.census.is_ok(), "{:?}\n{d}", c1b.census);
    let r = c1b.row(4, "cf");
    assert_eq!(r.class, RowClass::N, "{d}");
    assert_eq!(r.proposal_text, "spell_m legacy", "{d}");
}

/// FR3 F2, a variant: a using-shadow counts as itself (§11.1), so its view is the
/// namespace of the using-declaration, not of what it names. `a::f(x)`, written
/// in a staying opening (so the name is spelled, not rerooted: RQ-15), finds
/// `legacy::a::f(int)` and, through `using legacy::b::f;` in `legacy::a`, the
/// shadow of `legacy::b::f(long)`: one namespace, `legacy::a`.
#[test]
fn rq_spell_view_using_shadow_is_its_own() {
    let s = one(
        "rq-view-shadow",
        &[(
            "a.cpp",
            "namespace legacy::a { inline int f(int) { return 1; } }\nnamespace legacy::b { inline int f(long) { return 2; } }\nnamespace legacy::a { using legacy::b::f; }\nnamespace legacy { template <class T> int w(T x) { return a::f(x); } }\nint u() { return legacy::w(1); }\n",
        )],
        None,
        "stay legacy::w\n",
    );
    let d = dump(&s);
    let r = s.row(4, "a::f");
    assert_eq!(r.class, RowClass::N, "{d}");
    assert_eq!(r.proposal_text, "spell_m legacy::a", "{d}");
}

// ---------------------------------------------------------------------------
// WP-248 FR4: rules whose answer depends on an order or a source no test pinned.

/// FR4 F1: class L reads the found declarations (§11.3, the sources P0 reads)
/// when the row has no record of its own. A dependent `legacy::C::sm(t)` has no
/// `found` or `entity`; its definition set is `C::sm(int)`, `C::sm(long)`, class
/// members, so it is L as the non-dependent `legacy::C::sm(1)` is (review-248 d:
/// as class N it got the view `legacy`, and clang 19 rejects `::legacy::sm(t)`,
/// `cxx/member_dep.cpp`). Variants: an unqualified dependent call in a member
/// function template finding the class's overloads is L; a dependent call whose
/// set holds namespace members only stays N.
#[test]
fn rq_row_class_l_dependent_class_member_set() {
    let s = case(
        "rq-l-dep-member-set",
        &[(
            "a.cpp",
            "namespace legacy { struct C { static int sm(int) { return 1; } static int sm(long) { return 2; } template <class T> int w(T t) { return sm(t); } }; inline int f(int) { return 3; } inline int f(long) { return 4; } }\nint nd() { return legacy::C::sm(1); }\ntemplate <class T> int w(T t) { return legacy::C::sm(t); }\nint u() { return w(1) + legacy::C{}.w(1); }\ntemplate <class T> int v(T t) { return legacy::f(t); }\nint x = v(1);\n",
        )],
        "legacy",
        &[],
    );
    let d = dump(&s);
    let nd = s.row(2, "legacy::C::sm");
    assert!(nd.facts.starts_with("dep=false"), "{d}");
    assert_eq!(nd.class, RowClass::L, "{d}");
    let dep = s.row(3, "legacy::C::sm");
    assert!(dep.facts.starts_with("dep=true") && dep.facts.contains("found=- entity=-"), "{d}");
    assert!(dep.facts.contains("C::sm(int)") && dep.facts.contains("C::sm(long)"), "{d}");
    assert_eq!(dep.class, RowClass::L, "{d}");
    let inner = s.row(1, "sm");
    assert!(inner.facts.starts_with("dep=true"), "{d}");
    assert_eq!(inner.class, RowClass::L, "{d}");
    let ns = s.row(5, "legacy::f");
    assert!(ns.facts.starts_with("dep=true") && ns.facts.contains("found=- entity=-"), "{d}");
    assert_eq!(ns.class, RowClass::N, "{d}");
}

/// FR4 F3, then RQ-14 (§11.3; design 195-Ka §3.1): a row whose found declaration
/// is a namespace proposes nothing (`Prefix`, no view), whether it qualifies a
/// name (`legacy::a::C`, `a::C`) or is a directive's target (a name with no
/// anchor). The rooted `legacy::a::C` at file scope is `reroot` (RQ-15), with no
/// view; `a::C` in a staying opening is spelled, its anchor `C` having the class's
/// holding namespace as its view. The member after the anchor (`sm`) is a `Tail`.
#[test]
fn rq_spell_view_namespace_row() {
    let s = one(
        "rq-view-ns-row",
        &[(
            "a.cpp",
            "namespace legacy::a { struct C { static int sm(int) { return 1; } }; }\nusing namespace legacy::a;\nint u() { return legacy::a::C::sm(1); }\nnamespace legacy { inline int k() { return a::C::sm(1); } }\n",
        )],
        None,
        "stay legacy::k\n",
    );
    let d = dump(&s);
    for (line, text) in [(2, "legacy"), (2, "legacy::a"), (3, "legacy"), (3, "legacy::a"), (4, "a")]
    {
        let r = s.row(line, text);
        assert_eq!(r.proposal, Proposal::Prefix, "line {line} `{text}`: {d}");
        assert_eq!(r.view, "", "line {line} `{text}`: {d}");
        assert!(!r.site, "line {line} `{text}`: {d}");
    }
    let c = s.row(3, "legacy::a::C");
    assert_eq!(c.proposal_text, "reroot", "{d}");
    assert_eq!(c.view, "", "{d}");
    assert!(c.site, "{d}");
    assert_eq!(s.row(3, "legacy::a::C::sm").proposal, Proposal::Tail, "{d}");
    let c = s.row(4, "a::C");
    assert_eq!(c.proposal_text, "spell_m legacy::a", "{d}");
    assert_eq!(c.view, "legacy::a", "{d}");
    assert!(c.site, "{d}");
    assert_eq!(s.row(4, "a::C::sm").proposal, Proposal::Tail, "{d}");
    // The rows naming a namespace are counted: `legacy` and `legacy::a` of the
    // directive and of the call, and `a` in the staying opening.
    assert_eq!(s.counters["m4.rq.names_namespace"], 5, "{d}");
}

/// FR4 sweep: class L's context walk passes through Kiln's transparent contexts
/// (`Ast::is_transparent`: linkage specifications, unscoped enumerations), so an
/// unscoped enumerator or an `extern "C++"` function of a namespace is not local;
/// an unscoped enumerator of a class is. A structured binding is local by its
/// context, not its kind: one in a block is L, one at namespace scope is a
/// member of the namespace ([dcl.struct.bind]: the names are introduced in the
/// declaration's scope), so `legacy::pa` is N (it was L by kind before FR4).
#[test]
fn rq_row_class_l_transparent_contexts() {
    let s = case(
        "rq-l-transparent",
        &[(
            "a.cpp",
            "namespace legacy { enum U { u }; extern \"C++\" { inline int lf() { return 1; } } struct C { enum { cu }; }; struct P { int a, b; }; auto [pa, pb] = P{}; }\nint g() { auto [x, y] = legacy::P{}; return legacy::u + legacy::lf() + legacy::C::cu + x + y + legacy::pa; }\n",
        )],
        "legacy",
        &[],
    );
    let d = dump(&s);
    assert_eq!(s.row(2, "legacy::u").class, RowClass::N, "{d}");
    assert_eq!(s.row(2, "legacy::lf").class, RowClass::N, "{d}");
    assert_eq!(s.row(2, "legacy::C::cu").class, RowClass::L, "{d}");
    assert_eq!(s.row(2, "x").class, RowClass::L, "{d}");
    let pa = s.row(2, "legacy::pa");
    assert_eq!(pa.class, RowClass::N, "{d}");
    assert_eq!(pa.proposal_text, "reroot", "{d}");
}

/// FR4 sweep: class X reads Kiln's `REF_INEXACT` (§11.3; Kiln §18.2.1): an
/// operator-function-id with a directive between its tokens is not one run of
/// text, so its range is its first token only, and the row is X although that
/// token is plain owned text.
#[test]
fn rq_row_class_x_inexact() {
    let s = case(
        "rq-x-inexact",
        &[(
            "a.cpp",
            "namespace legacy { struct V {}; inline bool operator==(V, V) { return true; } }\nbool b = legacy::operator\n#define Q 1\n==(legacy::V{}, legacy::V{});\n",
        )],
        "legacy",
        &[],
    );
    let d = dump(&s);
    let r: Vec<&RowView> = s.rows.iter().filter(|r| r.line == 2 && r.role == "expr").collect();
    assert_eq!(r.len(), 1, "{d}");
    assert_eq!(r[0].class, RowClass::X, "{d}");
    assert!(!r[0].site, "{d}");
}

/// FR4 sweep: `side_text`'s leader rules (§11.3). From inside a moving opening
/// (holder `M`), with the found declaration `M`:
/// - a leader after `decltype(…)::` (a specifier link) whose anchor is not
///   local: `unseen` (`specifier`, design 253r2 §2.3; FR1 kept it);
/// - a leader naming a namespace below the root (`a::f`, path `legacy::a`, not a
///   prefix of `--from`) is not the root's text: the holder decides; read from
///   its route set (Kiln K-g, WP-4163; before it an exposed step, design 253r2
///   §2.4, `unseen`): `keep`;
/// - a leader naming a namespace alias of the root (`L::f`, the alias at file
///   scope, `Out`) is a step, not the anchor (RQ-14 amended): `L` is `Prefix`,
///   the walk enters what `L` denotes in the image (`M`: only movers are found
///   through it, so its target is respelled), and the anchor `f` needs `M`:
///   `keep`;
/// - control: `legacy::f` starts at the root's name: `reroot`.
#[test]
fn rq_side_text_leader_rules() {
    let s = case(
        "rq-leader-rules",
        &[(
            "a.cpp",
            "namespace legacy { enum E { A }; namespace a { inline int f() { return 1; } } inline int f() { return 2; } }\nnamespace L = legacy;\nnamespace legacy { inline int g() { return decltype(E())::A + a::f() + L::f() + legacy::f(); } }\n",
        )],
        "legacy",
        &[],
    );
    let d = dump(&s);
    assert_eq!(s.side("legacy::g()", 3), Side::M, "{d}");
    // `decltype(E())::A`: a component after a specifier whose anchor is not
    // local is `unseen` (`specifier`, design 253r2 §2.3, §2.5 row Sp; FR1 kept
    // it). `a::f`: `a` has a route set (Kiln K-g, WP-4163; `unseen` before):
    // `keep`.
    for (text, want, cause) in
        [("decltype(E())::A", "unseen", Some("specifier")), ("a::f", "keep", None)]
    {
        let r = s.row(3, text);
        assert_eq!(r.class, RowClass::N, "`{text}`: {d}");
        assert_eq!((r.proposal_text.as_str(), r.unseen), (want, cause), "`{text}`: {d}");
    }
    assert_eq!(s.row(3, "L").proposal, Proposal::Prefix, "{d}");
    let lf = s.row(3, "L::f");
    assert_eq!((lf.class, lf.proposal_text.as_str()), (RowClass::N, "keep"), "{d}");
    assert_eq!(s.row(3, "legacy::f").proposal_text, "reroot", "{d}");
}

/// FR4 sweep: an `elaborated` row's T/D split reads Kiln's holder (§11.3, Kiln
/// §18.3): a friend class template declarator (`template <class T> friend struct
/// F;`) is D, as `friend struct F;` is; a redeclaring `struct S;` is T.
#[test]
fn rq_row_class_friend_template_tag() {
    let s = case(
        "rq-friend-template-tag",
        &[(
            "a.cpp",
            "namespace legacy { template <class T> struct F; struct G; struct H { template <class T> friend struct F; friend struct G; }; struct G; }\n",
        )],
        "legacy",
        &[],
    );
    let d = dump(&s);
    let at = |text: &str| -> Vec<RowClass> {
        s.rows
            .iter()
            .filter(|r| r.line == 1 && r.text == text && r.role == "elaborated")
            .map(|r| r.class)
            .collect()
    };
    let f = at("F");
    assert!(!f.is_empty() && f.iter().all(|&c| c == RowClass::D), "{d}");
    let g = at("G");
    assert!(g.contains(&RowClass::D) && g.contains(&RowClass::T), "{d}");
}

/// FR4 sweep, then RQ-14: only the anchor of a class D or N written name has a
/// claim site (§11.3, `m4.rq.sites`); L, O, A and T names in plain owned text
/// have none, nor has a `Prefix` row (`legacy` in `legacy::V`).
#[test]
fn rq_sites_only_d_and_n() {
    let s = case(
        "rq-sites-dn",
        &[(
            "a.cpp",
            "namespace legacy { struct V {}; inline V operator+(V, V) { return {}; } inline int h(V) { return 0; } struct S {}; struct S; }\nint g(int p) { legacy::V v = legacy::V{} + legacy::V{}; return h(v) + p; }\nnamespace other { using legacy::S; }\n",
        )],
        "legacy",
        &[],
    );
    let d = dump(&s);
    let mut seen = std::collections::BTreeSet::new();
    let mut prefixes = 0;
    for r in &s.rows {
        if matches!(r.proposal, Proposal::Prefix | Proposal::Tail) {
            prefixes += 1;
            assert!(!r.site, "{r:?}\n{d}");
            continue;
        }
        if r.class != RowClass::X {
            seen.insert(r.class);
        }
        let want = matches!(r.class, RowClass::D | RowClass::N);
        assert_eq!(r.site, want, "{r:?}\n{d}");
    }
    assert_eq!(prefixes, 4, "{d}");
    for c in [RowClass::L, RowClass::O, RowClass::A, RowClass::T, RowClass::D, RowClass::N] {
        assert!(seen.contains(&c), "no {c:?} row\n{d}");
    }
    let sites = s.rows.iter().filter(|r| r.site).count() as u64;
    assert_eq!(s.counters["m4.rq.sites"], sites, "{d}");
    assert_eq!(s.sites.len() as u64, sites, "{d}");
}

/// FR4 sweep: a root opening is a namespace whose path, unnamed components
/// included, is `--from` (§11.1): `legacy` inside an unnamed namespace is not
/// one, so its members are `Out`.
#[test]
fn rq_world_root_path_with_unnamed() {
    let s = case(
        "rq-root-anon",
        &[(
            "a.cpp",
            "namespace { namespace legacy { inline int f() { return 1; } } }\nnamespace legacy { inline int f() { return 2; } }\n",
        )],
        "legacy",
        &[],
    );
    let d = dump(&s);
    assert_eq!(s.side("(anonymous namespace)::legacy::f()", 1), Side::Out, "{d}");
    assert_eq!(s.side("legacy::f()", 2), Side::M, "{d}");
}

/// FR4 sweep: Kiln's token-less selections are counted, not rows (§11.1): a
/// range-for over a class with member `begin`/`end` selects them with no written
/// name.
#[test]
fn rq_token_less_counted() {
    let s = case(
        "rq-token-less",
        &[(
            "a.cpp",
            "namespace legacy { struct R { int* begin() { return nullptr; } int* end() { return nullptr; } }; }\nint g() { int n = 0; for (int i : legacy::R{}) n += i; return n; }\n",
        )],
        "legacy",
        &[],
    );
    let d = dump(&s);
    assert!(s.counters["m4.rq.token_less"] >= 2, "{:?}\n{d}", s.counters);
    assert!(!s.rows.iter().any(|r| r.text == "begin" || r.text == "end"), "{d}");
}

/// FR4 sweep: class L by kind (§11.3) covers every template parameter, whose
/// semantic context is the template's own (a namespace), so the context walk
/// alone would not make it local: a non-type and a template template parameter
/// are L, as a type parameter is (`rq_row_class_local`).
#[test]
fn rq_row_class_l_template_parameter_kinds() {
    let s = case(
        "rq-l-template-parms",
        &[(
            "a.cpp",
            "namespace legacy { template <class T> struct B {}; template <int N, template <class> class TT> inline int k() { return N + int(sizeof(TT<int>)); } inline int u() { return k<1, B>(); } }\n",
        )],
        "legacy",
        &[],
    );
    let d = dump(&s);
    assert_eq!(s.row(1, "N").class, RowClass::L, "{d}");
    let tt: Vec<&RowView> = s.rows.iter().filter(|r| r.text == "TT").collect();
    assert!(!tt.is_empty() && tt.iter().all(|r| r.class == RowClass::L), "{d}");
}

/// FR4 sweep: H checks the units of a root opening (§11.2, §9 M1), not its
/// using-directives, `static_assert`s or empty declarations, which have no unit
/// of their own. A kept opening (its caller held by a read-only dependency's
/// declaration, as `c1`) holding them breaks no H, and the census accepts it. (A
/// using-declaration is a unit of its own, so beside a held caller it makes the
/// opening mixed and renamed whole on `main`; its shadow is skipped.)
#[test]
fn rq_world_h_skips_non_units() {
    let s = one(
        "rq-h-non-units",
        &[
            (
                "dep/dep.h",
                "namespace legacy { extern \"C\" int cf(int); }\nnamespace other { inline int x() { return 1; } }\n",
            ),
            (
                "a.cpp",
                "#include \"dep/dep.h\"\nint cf(long) { return 2; }\nnamespace legacy { int g() { return cf(1); } using namespace other; static_assert(true); ; }\nint main() { return legacy::g(); }\n",
            ),
        ],
        Some("dep"),
        "",
    );
    let d = dump(&s);
    assert_eq!(s.side("legacy::g()", 3), Side::S, "{d}");
    assert!(s.h_violations.is_empty(), "{:?}\n{d}", s.h_violations);
    assert!(s.census.is_ok(), "{:?}\n{d}", s.census);
}

// ---------------------------------------------------------------------------
// WP-253 (195-Ka A2): P0 once per written name, at its anchor (RQ-14, §11.3).

/// The rows of a name, by text, on one line: `(proposal name, class, site)`.
fn name_rows(s: &Seen, line: u32, texts: &[&str]) -> Vec<(&'static str, RowClass, bool)> {
    texts
        .iter()
        .map(|t| {
            let r = s.row(line, t);
            (r.proposal.name(), r.class, r.site)
        })
        .collect()
}

/// RQ-14, RQ-15: a name anchored at a stayer keeps and one anchored at a mover
/// re-enters the root on `M` (`reroot`), although both are qualified by the same
/// namespace, opened on both sides (a
/// kept opening and a renamed one); the `legacy` rows propose nothing. Inside the
/// moving opening an unqualified call of the stayer spells toward `S`, and a
/// rooted one keeps.
#[test]
fn rq_name_anchor_stayer_keeps() {
    let s = one(
        "rq-name-stayer",
        &[(
            "a.cpp",
            "namespace legacy { inline int k() { return 0; } }\nnamespace legacy { inline int g() { return 1; } }\nint u() { return legacy::k() + legacy::g() + ::legacy::k(); }\nnamespace legacy { int w() { return k() + g() + legacy::k(); } }\n",
        )],
        None,
        "stay legacy::k()\n",
    );
    let d = dump(&s);
    assert!(s.h_violations.is_empty(), "{d}");
    assert_eq!(s.row(3, "legacy::k").proposal_text, "keep", "{d}");
    assert_eq!(s.row(3, "legacy::g").proposal_text, "reroot", "{d}");
    assert_eq!(s.row(3, "::legacy::k").proposal_text, "keep", "{d}");
    for r in s.rows.iter().filter(|r| r.text == "legacy" || r.text == "::legacy") {
        assert_eq!((r.proposal, r.site), (Proposal::Prefix, false), "{d}");
    }
    assert_eq!(s.row(4, "k").proposal_text, "spell_s legacy", "{d}");
    assert_eq!(s.row(4, "g").proposal_text, "keep", "{d}");
    assert_eq!(s.row(4, "legacy::k").proposal_text, "keep", "{d}");
}

/// RQ-14: the rows before the anchor are `Prefix` with no site, counted in
/// `m4.rq.p0.<c>.prefix`; one written name is one site and one `m4.rq.names`.
#[test]
fn rq_name_prefix_rows_have_no_site() {
    let s = one(
        "rq-name-prefix",
        &[(
            "a.cpp",
            "namespace legacy { namespace a { namespace b { inline int f() { return 1; } } } }\nint u() { return legacy::a::b::f(); }\n",
        )],
        None,
        "",
    );
    let d = dump(&s);
    assert_eq!(
        name_rows(&s, 2, &["legacy", "legacy::a", "legacy::a::b", "legacy::a::b::f"]),
        [
            ("prefix", RowClass::N, false),
            ("prefix", RowClass::N, false),
            ("prefix", RowClass::N, false),
            ("reroot", RowClass::N, true),
        ],
        "{d}"
    );
    for (k, v) in [
        ("m4.rq.rows", 4),
        ("m4.rq.names", 1),
        ("m4.rq.sites", 1),
        ("m4.rq.p0.n.prefix", 3),
        ("m4.rq.p0.n.reroot", 1),
        ("m4.rq.names_namespace", 3),
    ] {
        assert_eq!(s.counters[k], v, "{k}: {d}");
    }
    assert_eq!(s.sites.len(), 1, "{d}");
}

/// RQ-14 amended (design 253r §2.1): a namespace alias is a step, not an anchor;
/// the walk needs its placement and enters what it denotes. The three positions
/// (review-253 F6), everything moving: `namespace legacy { namespace x { y } namespace
/// L = x; f }`, `namespace NA = legacy;` and `namespace Q = legacy::L;` at file
/// scope (`Out`).
/// - middle, `legacy::L::y()`: the root, then `L` (`M`), whose relative target
///   `x` has a route set (Kiln K-g, WP-4163 `3d7493648`; before it, an exposed
///   step from `M`, design 253r2 §2.4, §3, and `unseen`): `L` denotes `M` and
///   the name is `reroot`;
/// - terminal, `namespace Q = legacy::L` and `namespace NA = legacy`, class D:
///   only movers are found through them, so each target is respelled
///   (design 09 U3): `spell_m`;
/// - leader, `NA::f()`, `Q::y()` and `NA::L::y()`: the alias denotes the movers'
///   view in the image, so each name is `keep`. With a part that stays the alias
///   is kept and a mover is spelled directly: `rq_alias_split_target_respells_mover`,
///   `rq_alias_of_moving_alias_not_keep`.
///
/// The alias rows are `Prefix`; `x` (the target of `L`) is a name with no anchor
/// and no `need` (`Prefix`, class D). `m4.rq.names_namespace` counts the rows
/// that find a namespace, not an alias (WP-248 re-check e, E7).
#[test]
fn rq_name_anchor_alias() {
    let s = one(
        "rq-name-alias",
        &[(
            "a.cpp",
            "namespace legacy { namespace x { inline int y() { return 1; } } namespace L = x; inline int f() { return 2; } }\nnamespace NA = legacy;\nnamespace Q = legacy::L;\nint u() { return NA::f() + legacy::L::y() + Q::y() + NA::L::y(); }\n",
        )],
        None,
        "",
    );
    let d = dump(&s);
    assert_eq!(
        name_rows(&s, 4, &["legacy", "legacy::L", "legacy::L::y"]),
        [
            ("prefix", RowClass::N, false),
            ("prefix", RowClass::N, false),
            // Kiln K-g (WP-4163): `reroot` (`unseen` before).
            ("reroot", RowClass::N, true)
        ],
        "{d}"
    );
    assert_eq!(
        name_rows(&s, 3, &["legacy", "legacy::L"]),
        // The alias names the movers' view, so its target is respelled.
        [("prefix", RowClass::N, false), ("spell_m", RowClass::D, true)],
        "{d}"
    );
    for text in ["NA::f", "Q::y", "NA::L::y"] {
        let r = s.row(4, text);
        assert_eq!(
            (r.class, r.proposal_text.as_str(), r.site, r.unseen),
            (RowClass::N, "keep", true, None),
            "{text}: {d}"
        );
    }
    let aliases: Vec<&RowView> = s
        .rows
        .iter()
        .filter(|r| r.line == 4 && matches!(r.text.as_str(), "NA" | "Q" | "NA::L"))
        .collect();
    assert_eq!(aliases.len(), 4, "{d}");
    assert!(aliases.iter().all(|r| r.proposal == Proposal::Prefix && !r.site), "{d}");
    assert_eq!(s.row(1, "x").proposal, Proposal::Prefix, "{d}");
    assert_eq!(s.row(1, "x").class, RowClass::D, "{d}");
    // `x` and `legacy` (alias targets) and the call's `legacy`.
    assert_eq!(s.counters["m4.rq.names_namespace"], 4, "{d}");
}

/// RQ-14 under nested namespaces opened on both sides: `legacy::a` has a kept
/// opening (`ka` stays) and a renamed one (`ga` moves); every namespace row is a
/// `Prefix`. A rooted name whose found declaration moves is `reroot` (RQ-15),
/// whatever namespaces, inline ones included, it passes; an unrooted name in the
/// moving opening that finds the stayer is spelled toward `S` through its
/// holding namespace. A nested namespace definition (`namespace legacy::c::d {`)
/// writes no rows.
#[test]
fn rq_name_anchor_nested_namespaces() {
    let s = one(
        "rq-name-nested",
        &[(
            "a.cpp",
            "namespace legacy::a { inline int ka() { return 0; } }\nnamespace legacy::a { inline int ga() { return 1; } }\nnamespace legacy { inline namespace v1 { inline int iv() { return 3; } } }\nnamespace legacy::c::d { inline int f() { return 4; } }\nint u() { return legacy::a::ka() + legacy::a::ga() + legacy::iv() + legacy::v1::iv() + legacy::c::d::f(); }\nnamespace legacy { int w() { return a::ka() + a::ga(); } }\n",
        )],
        None,
        "stay legacy::a::ka()\n",
    );
    let d = dump(&s);
    assert!(s.h_violations.is_empty(), "{d}");
    assert!(s.rows.iter().all(|r| r.line == 5 || r.line == 6), "{d}");
    for r in &s.rows {
        let ns = matches!(
            r.text.as_str(),
            "legacy" | "legacy::a" | "legacy::v1" | "legacy::c" | "legacy::c::d" | "a"
        );
        assert_eq!(r.proposal == Proposal::Prefix, ns, "{r:?}\n{d}");
        assert_eq!(r.site, !ns, "{r:?}\n{d}");
    }
    for (line, text, want) in [
        (5, "legacy::a::ka", "keep"),
        (5, "legacy::a::ga", "reroot"),
        (5, "legacy::iv", "reroot"),
        (5, "legacy::v1::iv", "reroot"),
        (5, "legacy::c::d::f", "reroot"),
        // `a` from a moving opening has a route set (Kiln K-g, WP-4163
        // `3d7493648`; before it an exposed step, design 253r2 §2.4, `unseen`):
        // read, it leaves `M`.
        (6, "a::ka", "spell_s legacy::a"),
        (6, "a::ga", "keep"),
    ] {
        assert_eq!(s.row(line, text).proposal_text, want, "{text}: {d}");
    }
}

/// RQ-14: in `legacy::C::type` the anchor is `C`; the rows after it (members of
/// the class, class L, or an unscoped enumerator, class N) are `Tail`s and do not
/// decide the name's class, which is the anchor's (N, with a site).
#[test]
fn rq_name_anchor_class_then_member() {
    let s = one(
        "rq-name-member",
        &[(
            "a.cpp",
            "namespace legacy { enum E { A }; enum class F { B }; struct C { using type = int; static int sf() { return 1; } }; }\nint u() { legacy::C::type t = 0; return legacy::E::A + int(legacy::F::B) + legacy::C::sf() + t; }\n",
        )],
        None,
        "",
    );
    let d = dump(&s);
    let anchor = ("reroot", RowClass::N, true);
    let prefix = ("prefix", RowClass::N, false);
    for (texts, tail) in [
        (["legacy", "legacy::C", "legacy::C::type"], ("tail", RowClass::L, false)),
        (["legacy", "legacy::C", "legacy::C::sf"], ("tail", RowClass::L, false)),
        (["legacy", "legacy::E", "legacy::E::A"], ("tail", RowClass::N, false)),
        (["legacy", "legacy::F", "legacy::F::B"], ("tail", RowClass::L, false)),
    ] {
        let got: Vec<_> = texts
            .iter()
            .map(|t| {
                let rs: Vec<&RowView> =
                    s.rows.iter().filter(|r| r.line == 2 && r.text == *t).collect();
                let r = rs[0];
                assert!(rs.iter().all(|x| (x.proposal, x.class) == (r.proposal, r.class)), "{d}");
                (r.proposal.name(), r.class, r.site)
            })
            .collect();
        assert_eq!(got, [prefix, anchor, tail], "{texts:?}: {d}");
    }
}

/// RQ-14 (§3.1): a name whose terminal is a declarator-id is class D, its site at
/// the anchor: `int legacy::C::f() {}` (anchor `C`, `f` a `Tail`) and
/// `int legacy::v = 1;` (anchor `v`).
#[test]
fn rq_name_anchor_declarator_is_d() {
    let s = one(
        "rq-name-declarator",
        &[(
            "a.cpp",
            "namespace legacy { struct C { int f(); }; extern int v; }\nint legacy::C::f() { return 1; }\nint legacy::v = 1;\n",
        )],
        None,
        "",
    );
    let d = dump(&s);
    assert_eq!(
        name_rows(&s, 2, &["legacy", "legacy::C", "legacy::C::f"]),
        [
            ("prefix", RowClass::N, false),
            ("reroot", RowClass::D, true),
            ("tail", RowClass::L, false)
        ],
        "{d}"
    );
    assert_eq!(
        name_rows(&s, 3, &["legacy", "legacy::v"]),
        [("prefix", RowClass::N, false), ("reroot", RowClass::D, true)],
        "{d}"
    );
}

/// RQ-14: a template argument is a written name of its own, with its own anchor
/// and site: `legacy::Box<legacy::V>::f()` is two names, and so is the
/// out-of-line member definition's `legacy::Box<T>::f`.
#[test]
fn rq_name_template_argument_is_its_own_name() {
    let s = one(
        "rq-name-targ",
        &[(
            "a.cpp",
            "namespace legacy { struct V {}; template <class T> struct Box { static int f(); }; }\ntemplate <class T> int legacy::Box<T>::f() { return 1; }\nint u() { return legacy::Box<legacy::V>::f(); }\n",
        )],
        None,
        "",
    );
    let d = dump(&s);
    let on3: Vec<&RowView> = s.rows.iter().filter(|r| r.line == 3).collect();
    let anchors: Vec<&&RowView> = on3.iter().filter(|r| r.site).collect();
    assert_eq!(anchors.len(), 2, "{d}");
    assert!(anchors.iter().all(|r| r.proposal_text == "reroot"), "{d}");
    assert_eq!(on3.iter().filter(|r| r.proposal == Proposal::Prefix).count(), 2, "{d}");
    assert_eq!(on3.iter().filter(|r| r.proposal == Proposal::Tail).count(), 1, "{d}");
    let mut spans: Vec<(u32, u32)> = s.sites.iter().map(|x| (x.lo, x.hi)).collect();
    spans.sort_unstable();
    assert!(spans.windows(2).all(|w| w[0].1 <= w[1].0), "sites overlap: {spans:?}\n{d}");
    let decl: Vec<&RowView> = s.rows.iter().filter(|r| r.line == 2 && r.site).collect();
    assert_eq!(decl.len(), 1, "{d}");
    assert_eq!(decl[0].class, RowClass::D, "{d}");
}

/// RQ-14: a name that ends in a namespace (a using-directive's or an alias's
/// target) has no anchor: the terminal is class D (decided by the fold). A
/// directive's rows are each a `Prefix` with no site. An alias's target is a site
/// where the alias names the movers' view.
#[test]
fn rq_name_terminal_namespace_is_d() {
    let s = one(
        "rq-name-terminal-ns",
        &[(
            "a.cpp",
            "namespace legacy { namespace a { inline int f() { return 1; } } }\nusing namespace legacy::a;\nnamespace Q = legacy::a;\nnamespace legacy { using namespace a; }\n",
        )],
        None,
        "",
    );
    let d = dump(&s);
    for (line, texts, role) in
        [(2, &["legacy", "legacy::a"][..], "using-directive"), (4, &["a"][..], "using-directive")]
    {
        let rows = name_rows(&s, line, texts);
        assert!(rows.iter().all(|&(p, _, site)| p == "prefix" && !site), "{d}");
        let t = s.row(line, texts[texts.len() - 1]);
        assert_eq!((t.role, t.class), (role, RowClass::D), "{d}");
    }
    // Nothing stays in `legacy::a`, so the alias's target is respelled (design 09 U3).
    let target = s.row(3, "legacy::a");
    assert_eq!((target.role, target.class), ("ns-alias", RowClass::D), "{d}");
    assert_eq!((target.proposal_text.as_str(), target.site), ("spell_m legacy::a", true), "{d}");
    assert_eq!(s.sites.len(), 1, "{d}");
    assert_eq!(s.counters["m4.rq.names"], 3, "{d}");
}

/// RQ-14: an anchor with nothing found gives `None` for its name; nothing is
/// guessed from a namespace: the dependent unqualified `q(t)` with no
/// declaration in scope is `None` (class A). `decltype(t)::v` in a template
/// is `Keep` (class L) from Kiln's dependent type-member classification,
/// with no entity yet. In `legacy::C<T>::g`, the anchor `C` resolved and
/// the dependent `g` after it is a `Tail`.
#[test]
fn rq_name_anchor_none() {
    let s = one(
        "rq-name-none",
        &[(
            "a.cpp",
            "namespace legacy { template <class T> struct C { static int g() { return 1; } }; }\ntemplate <class T> int h(T t) { return decltype(t)::v + legacy::C<T>::g() + q(t); }\n",
        )],
        None,
        "",
    );
    let d = dump(&s);
    let v = s.row(2, "decltype(t)::v");
    assert!(v.facts.contains("found=- entity=-"), "{d}");
    assert_eq!(
        (v.proposal, v.unseen, v.class, v.site),
        (Proposal::Keep, None, RowClass::L, false),
        "{d}"
    );
    let q = s.row(2, "q");
    assert!(q.facts.contains("found=- entity=-"), "{d}");
    assert_eq!((q.proposal, q.class), (Proposal::None, RowClass::A), "{d}");
    assert_eq!(s.row(2, "legacy::C").proposal_text, "reroot", "{d}");
    assert_eq!(s.row(2, "legacy::C<T>::g").proposal, Proposal::Tail, "{d}");
}

/// RQ-14: an anchor whose found declarations are on two sides is `Split` for the
/// whole name: a dependent qualified call whose definition set holds a stayer
/// (`f(int)`, kept opening) and a mover (`f(long)`).
#[test]
fn rq_name_anchor_split() {
    let s = one(
        "rq-name-split",
        &[(
            "a.cpp",
            "namespace legacy { inline int f(int) { return 0; } }\nnamespace legacy { inline int f(long) { return 1; } }\ntemplate <class T> int h(T t) { return legacy::f(t); }\nint u() { return h(1); }\n",
        )],
        None,
        "stay legacy::f(int)\n",
    );
    let d = dump(&s);
    assert!(s.h_violations.is_empty(), "{d}");
    assert_eq!(
        name_rows(&s, 3, &["legacy", "legacy::f"]),
        [("prefix", RowClass::N, false), ("split", RowClass::N, true)],
        "{d}"
    );
}

/// RQ-14, RQ-18: contests compare (outcome, side, namespace path), never a
/// `DeclId`. In two include orders the namespace `legacy::a` holding the anchors
/// is a different declaration of each unit (its first opening differs), and the
/// proposals agree: nothing is contested. The names are written in a staying
/// opening, so they are spelled (RQ-15), not rerooted.
#[test]
fn rq_contest_compares_path_and_side() {
    let files = [
        ("x.h", "#pragma once\nnamespace legacy::a { inline int x() { return 0; } }\n"),
        ("y.h", "#pragma once\nnamespace legacy::a { inline int y() { return 1; } }\n"),
        ("s.h", "#pragma once\nnamespace legacy { inline int u() { return a::x() + a::y(); } }\n"),
        (
            "a.cpp",
            "#include \"x.h\"\n#include \"y.h\"\n#include \"s.h\"\nint a() { return legacy::u(); }\n",
        ),
        (
            "b.cpp",
            "#include \"y.h\"\n#include \"x.h\"\n#include \"s.h\"\nint b() { return legacy::u(); }\n",
        ),
    ];
    let seen = many("rq-contest-path", &files, None, "stay legacy::u\n", &["a.cpp", "b.cpp"]);
    let d = dumps(&seen);
    for s in &seen {
        assert_eq!(s.row(2, "a::x").proposal_text, "spell_m legacy::a", "{d}");
        assert_eq!(s.row(2, "a::y").proposal_text, "spell_m legacy::a", "{d}");
    }
    let t = tally(&seen);
    assert_eq!((t.shared(), t.contested()), (2, 0), "{t:?}\n{d}");
}

/// `m4.rq.contested_side` (design 195-Ka §3.3): one C-linkage entity declared on
/// two sides (`::cf`, `Out`; `legacy::cf` in an owned header the policy keeps,
/// `S`); a shared header's unqualified `cf(1)`, in a moving opening of `legacy`,
/// finds the first in one observer (`keep`: `need(Out)`) and the second, a
/// member of `legacy`, in the other (`spell_s legacy`: `need(S)` from `M`). The
/// contest is the same entity on two sides, not two overload sets. (Not a
/// read-only dependency's `legacy::cf`: since WP-234 a call to it holds the
/// caller, so `u` would stay and both observers keep.)
///
/// FR1's shape (`cf(1)` at file scope, the second found through `using
/// namespace legacy;` at file scope) keeps in both observers since phase B
/// walks the directive (253r2 §2.2): it holds (`Out`) and denotes `S` as
/// written, and `cf` needs `S`. Not contested.
#[test]
fn rq_contest_c_linkage_is_contested_side() {
    let files = [
        ("c.h", "#pragma once\nextern \"C\" int cf(int);\n"),
        ("d.h", "#pragma once\nnamespace legacy { extern \"C\" int cf(int); }\n"),
        ("s.h", "#pragma once\nnamespace legacy { inline int u() { return cf(1); } }\n"),
        ("a.cpp", "#include \"c.h\"\n#include \"s.h\"\nint a() { return legacy::u(); }\n"),
        ("b.cpp", "#include \"d.h\"\n#include \"s.h\"\nint b() { return legacy::u(); }\n"),
    ];
    let seen = many("rq-contest-side", &files, None, "stay legacy::cf(int)\n", &["a.cpp", "b.cpp"]);
    let d = dumps(&seen);
    let t = tally(&seen);
    assert_eq!(seen[0].row(2, "cf").proposal_text, "keep", "{d}");
    assert_eq!(seen[1].row(2, "cf").proposal_text, "spell_s legacy", "{d}");
    assert_eq!(
        (t.contested(), t.contested_h(), t.contested_side(), t.contested_split()),
        (1, 0, 1, 0),
        "{t:?}\n{d}"
    );
    let files = [
        ("c.h", "#pragma once\nextern \"C\" int cf(int);\n"),
        ("dep/d.h", "#pragma once\nnamespace legacy { extern \"C\" int cf(int); }\n"),
        ("s.h", "#pragma once\ninline int u() { return cf(1); }\n"),
        ("a.cpp", "#include \"c.h\"\n#include \"s.h\"\nint a() { return u(); }\n"),
        (
            "b.cpp",
            "#include \"dep/d.h\"\nusing namespace legacy;\n#include \"s.h\"\nint b() { return u(); }\n",
        ),
    ];
    let seen = many("rq-contest-side-udir", &files, Some("dep"), "", &["a.cpp", "b.cpp"]);
    let d = dumps(&seen);
    let t = tally(&seen);
    assert_eq!(seen[0].row(2, "cf").proposal_text, "keep", "{d}");
    assert_eq!(seen[1].row(2, "cf").proposal_text, "keep", "{d}");
    assert_eq!(t.contested(), 0, "{t:?}\n{d}");
}

/// `m4.rq.x.body_sites` and `m4.rq.x.body_pins` (design 195-Ka §4) count the
/// class X names whose every component is a token of an owned replacement
/// list. Since WP-373 such a name is tier-2 text (`spec/migrate.md` §11.8): an
/// owned macro whose replacement list spells a whole name is class N with a
/// landing of one site, however many observers expand it, and no body site.
/// `::legacy::f()` in the mover `h` and in `b.cpp` is one site; `a::g()` in the
/// stayer `k` another (written rooted, `::acme::a::g()`); `f()` (keep) in the
/// mover `h` a third, which keeps; a name spelled in a macro argument
/// (`ID(::legacy::f())`) is tier 1 (`spec/landed/migrate/WP-366.md`).
#[test]
fn rq_x_body_site_counters() {
    let files = [
        (
            "own.h",
            "#pragma once\nnamespace legacy { inline int f() { return 1; } namespace a { inline int g() { return 2; } } }\n#define CALLF() ::legacy::f()\n#define CALLG() a::g()\n#define CALLFR() f()\n#define ID(x) x\n",
        ),
        (
            "a.cpp",
            "#include \"own.h\"\nnamespace legacy { inline int k() { return CALLG(); } }\nnamespace legacy { int h() { return CALLF() + CALLFR(); } }\nint z() { return ID(::legacy::f()); }\n",
        ),
        ("b.cpp", "#include \"own.h\"\nint hb() { return CALLF(); }\n"),
    ];
    let seen = many("rq-x-body", &files, None, "stay legacy::k()\n", &["a.cpp", "b.cpp"]);
    let d = dumps(&seen);
    for s in &seen {
        assert!(s.h_violations.is_empty(), "{:?}\n{d}", s.h_violations);
        for r in s.rows.iter().filter(|r| r.text == "<macro>") {
            assert_eq!(r.class, RowClass::N, "{d}");
            assert_eq!(r.site, r.role == "expr", "{d}");
        }
        assert!(s.body_sites.is_empty(), "{:?}\n{d}", s.body_sites);
    }
    let t = tally(&seen);
    assert_eq!((t.body_sites(), t.body_pins()), (0, 0), "{t:?}\n{d}");
    let c = seen[0].claim("own.h", "a::g");
    assert_eq!(
        (c.stance, c.image.as_str(), c.tiers),
        (Stance::Replace, "::acme::a::g", 4),
        "{c:?}\n{d}"
    );
    let c = seen[1].claim("own.h", "::legacy::f");
    assert_eq!(
        (c.stance, c.image.as_str(), c.tiers),
        (Stance::Replace, "::acme::f", 4),
        "{c:?}\n{d}"
    );
}

/// RQ-2, RQ-14: a written name is one chain; a row qualifying two rows is a fork,
/// and the survey stops on it rather than pick one. Kiln records the dependent
/// pseudo-destructor `p->legacy::V::~V()` so (`V` and `~V` each qualified by
/// `legacy`; the non-dependent form is one chain); WP-253 handback, Kiln request.
#[test]
fn rq_name_fork_is_unclassified() {
    let s = one(
        "rq-name-fork",
        &[(
            "a.cpp",
            "namespace legacy { struct V { ~V() {} }; }\nvoid k(legacy::V* p) { p->legacy::V::~V(); }\ntemplate <class T> void m(T* p) { p->legacy::V::~V(); }\n",
        )],
        None,
        "",
    );
    let e = s.survey_error.as_deref().unwrap_or("");
    assert!(e.contains("unclassified row (RQ-2): the qualifier chain forks"), "{e}");
}

/// WP-248 re-check e N1: the "L by role" rule for `designator` (§11.3 L): a
/// designator in a template over a dependent type has no record (`found=-
/// entity=-`) and is L by its role, not `Unclassified`; a non-dependent one is L
/// by its field's context, and so is a label.
#[test]
fn rq_row_class_l_dependent_designator() {
    let s = one(
        "rq-l-designator",
        &[(
            "a.cpp",
            "namespace legacy { struct A { int a; int b; }; }\ntemplate <class T> T mk() { return T{.a = 1, .b = 2}; }\nlegacy::A x = mk<legacy::A>();\nint g() { legacy::A y{.a = 3}; lbl: if (y.a) goto lbl; return y.a; }\n",
        )],
        None,
        "",
    );
    let d = dump(&s);
    let dep: Vec<&RowView> = s
        .rows
        .iter()
        .filter(|r| r.role == "designator" && r.facts.starts_with("dep=true"))
        .collect();
    assert_eq!(dep.len(), 2, "{d}");
    for r in s.rows.iter().filter(|r| r.role == "designator" || r.role == "label") {
        assert_eq!(r.class, RowClass::L, "{r:?}\n{d}");
    }
    assert!(s.rows.iter().any(|r| r.role == "label"), "{d}");
}

/// WP-248 re-check e N3 (§11.3 X, RQ-14): a macro invocation in the middle of a
/// qualifier (`#define NS a`, `legacy::NS::f()`): both ends of the written name
/// are file text, but the component `NS` is spelled by a macro, so the name is
/// X with no site (an edit over the name would overwrite the invocation).
/// Variant: `legacy::C::MEM()` with `#define MEM sf`: since WP-387 the tail
/// never decides (H1 (a), macro-viability §3.1), so the row `legacy::C`, file
/// text up to its anchor `C`, is N with a site and `MEM` is never edited.
/// Control: `legacy::a::f()` is N with a site.
#[test]
fn rq_row_class_x_macro_mid_qualifier() {
    let s = one(
        "rq-x-mid-macro",
        &[(
            "a.cpp",
            "#define NS a\n#define MEM sf\nnamespace legacy { namespace a { inline int f() { return 1; } } struct C { static int sf() { return 2; } }; }\nint u() { return legacy::NS::f() + legacy::C::MEM(); }\nint w() { return legacy::a::f(); }\n",
        )],
        None,
        "",
    );
    let d = dump(&s);
    let f = s.row(4, "legacy::NS::f");
    assert_eq!((f.class, f.site), (RowClass::X, false), "{d}");
    let c = s.row(4, "legacy::C");
    assert_eq!((c.class, c.site), (RowClass::N, true), "{d}");
    assert!(s.rows.iter().filter(|r| r.line == 4 && r.text != "legacy::C").all(|r| !r.site), "{d}");
    let c = s.row(5, "legacy::a::f");
    assert_eq!((c.class, c.site), (RowClass::N, true), "{d}");
    assert_eq!(s.sites.len(), 2, "{d}");
}

/// The read-only header of the WP-1034 rows: `legacy::vend` stays.
const MACRO_LAST: &str = "namespace legacy { namespace vend { enum Id { real_id = 1, other_id = 2 }; inline int make(int x) { return x; } struct Class { static int member(); }; } }\n#define ALIAS_ID other_id\n#define MAKE(x) make(x)\n#define CLASS Class\n";

/// One unit in `legacy::proj` beside [`MACRO_LAST`], with `line` on its line 3.
fn macro_last(name: &str, line: &str) -> Seen {
    let main =
        format!("#include \"dep/vend.h\"\nnamespace legacy {{ namespace proj {{\n{line}\n}} }}\n");
    one(name, &[("dep/vend.h", MACRO_LAST), ("a.cpp", &main)], Some("dep"), "")
}

/// WP-1034 (`spec/migrate.md` §11.3 X, `spec/landed/migrate/WP-1034.md` §1): the qualifier is
/// file text and an object-like macro after its `::` spells the last name. The site is the
/// qualifier, which gets the path that it gets before a last name of the file (the control,
/// `vend::real_id`); the macro's use is not edited.
#[test]
fn rq_macro_last_name_object_like() {
    let s = macro_last(
        "rq-macro-last-object",
        "inline int f() { return vend::real_id; }\ninline int g() { return vend::ALIAS_ID; }",
    );
    let d = dump(&s);
    let real = s.claim("a.cpp", "vend::real_id");
    assert_eq!((real.stance, &real.image[..]), (Stance::Replace, "::legacy::vend::real_id"), "{d}");
    let alias = s.claim("a.cpp", "vend");
    assert_eq!((alias.stance, &alias.image[..]), (Stance::Replace, "::legacy::vend"), "{d}");
    assert_eq!((alias.tiers, real.tiers), (tiers::T0, tiers::T0), "{d}");
}

/// The same with a function-like macro: `vend::MAKE(1)`.
#[test]
fn rq_macro_last_name_function_like() {
    let s = macro_last("rq-macro-last-function", "inline int g() { return vend::MAKE(1); }");
    let made = s.claim("a.cpp", "vend");
    let want = (Stance::Replace, "::legacy::vend", tiers::T0);
    assert_eq!((made.stance, &made.image[..], made.tiers), want, "{}", dump(&s));
}

/// WP-1034 §1: a qualifier that names a namespace that moves gets the spelling of the
/// destination, led by `::` when it was, as before a last name of the file.
#[test]
fn rq_macro_last_name_in_a_namespace_that_moves() {
    let s = one(
        "rq-macro-last-moves",
        &[(
            "a.cpp",
            "#define LAST value\nnamespace legacy { namespace proj { inline int value = 1; } }\nint a() { return legacy::proj::LAST; }\nint b() { return ::legacy::proj::LAST; }\nint c() { return legacy::proj::value; }\n",
        )],
        None,
        "",
    );
    let d = dump(&s);
    for (text, image) in [
        ("legacy::proj", "acme::proj"),
        ("::legacy::proj", "::acme::proj"),
        ("legacy::proj::value", "acme::proj::value"),
    ] {
        let claim = s.claim("a.cpp", text);
        assert_eq!((claim.stance, &claim.image[..]), (Stance::Replace, image), "{d}");
    }
}

/// WP-1034 §1: a declarative name (class D) has the same site: a using-declaration, and the
/// member function that a friend declaration names.
#[test]
fn rq_macro_last_name_that_declares() {
    for line in ["using vend::ALIAS_ID;", "struct S { friend int vend::CLASS::member(); };"] {
        let s = macro_last("rq-macro-last-declares", line);
        let d = dump(&s);
        assert!(
            s.rows.iter().any(|r| r.class == RowClass::D && r.site && r.text == "<macro>"),
            "{d}"
        );
        let head = s.claim("a.cpp", "vend");
        assert_eq!((head.stance, &head.image[..]), (Stance::Replace, "::legacy::vend"), "{d}");
    }
}

/// WP-1034 §1: the qualifier is spelled in the form that the whole name has before a last name
/// of the file, here with no leading `::`, since the written one starts at `legacy`.
#[test]
fn rq_macro_last_name_keeps_the_written_form() {
    let s = one(
        "rq-macro-last-form",
        &[
            (
                "dep/vend.h",
                "#define LAST value\nnamespace legacy { namespace dep { inline int value = 1; } }\n",
            ),
            (
                "a.cpp",
                "#include \"dep/vend.h\"\nnamespace legacy { using namespace dep; inline int m() { return 1; } }\nint a() { return legacy::value; }\nint b() { return legacy::LAST; }\n",
            ),
        ],
        Some("dep"),
        "",
    );
    let d = dump(&s);
    let whole = s.claim("a.cpp", "legacy::value");
    assert_eq!((whole.stance, &whole.image[..]), (Stance::Replace, "legacy::dep::value"), "{d}");
    let line = s.claims().iter().filter(|c| c.text == "legacy" && c.image == "legacy::dep");
    assert_eq!(line.count(), 1, "{:#?}", s.claims());
}

/// WP-1034 §1: the edit of a qualifier has the rung that the edit of the whole name has before a
/// last name of the file: 1 for the written form and for a renamed root, 3 for the full path.
#[test]
fn rq_macro_last_name_has_the_rung_of_its_form() {
    let lib = "#define LAST value\nnamespace legacy { namespace dep { inline int value = 1; } }\n";
    for (i, (root, written, rungs)) in [
        // `legacy::dep` stays: the written form, with no leading `::` and with one.
        ("using namespace dep; inline int m() { return 1; } } namespace {", "legacy::", [1, 0]),
        ("using namespace dep; inline int m() { return 1; } } namespace {", "::legacy::", [1, 0]),
        // `legacy::proj` moves: its root is renamed.
        ("namespace proj { inline int value = 1; }", "legacy::proj::", [1, 0]),
        // `dep` is not found from `acme`: the full path.
        ("", "dep::", [0, 1]),
    ]
    .into_iter()
    .enumerate()
    {
        for last in ["LAST", "value"] {
            let main = format!(
                "#include \"dep/vend.h\"\nnamespace legacy {{ {root}\ninline int a() {{ return {written}{last}; }} }}\n"
            );
            let files = [("dep/vend.h", lib), ("a.cpp", &main[..])];
            let s = one(&format!("rq-macro-last-rung-{i}-{last}"), &files, Some("dep"), "");
            let got = [1, 3].map(|rung| {
                s.claim_counters().get(&format!("m4.rq.edits.rung{rung}")).copied().unwrap_or(0)
            });
            assert_eq!(got, rungs, "{written}{last}: {}", dump(&s));
        }
    }
}

/// WP-1034 §1: before a template-id whose name a macro spells the site is the qualifier too. The
/// row then has no place of the template-id's name (`Row::template_id`, WP-973): that is the
/// macro's use, and the claim's bytes are the qualifier's.
#[test]
fn rq_macro_last_name_of_a_template_id() {
    let lib = "namespace legacy { namespace vend { template <class A> long make(long v) { return v; } } }\n#define MAKE make\n";
    let main = "#include \"dep/vend.h\"\nnamespace legacy { namespace proj {\ntemplate <class T> long a(T v) { return vend::MAKE<int>(v); }\ninline long b() { return vend::MAKE<int>(1); }\ninline long c() { return vend::make<int>(1); }\n} }\n";
    let files = [("dep/vend.h", lib), ("a.cpp", main)];
    let s = one("rq-macro-last-template-id", &files, Some("dep"), "");
    let d = dump(&s);
    for line in [3, 4] {
        let row = s.row(line, "<macro>");
        assert_eq!((row.class, row.site), (RowClass::N, true), "{d}");
        assert!(!row.template_id, "{line}: {d}");
    }
    let row = s.row(5, "vend::make");
    assert!(row.site && row.template_id, "{d}");
    // Without the judge the dependent call is refused, at the qualifier.
    let heads = s.claims().iter().filter(|c| c.file == "a.cpp" && c.text == "vend");
    let heads: Vec<_> = heads.map(|c| (c.stance, &c.image[..])).collect();
    let want = [(Stance::Refuse, ""), (Stance::Replace, "::legacy::vend")];
    assert_eq!(heads, want, "{:#?}", s.claims());
}

/// WP-1034 §2: no site when the `::` is not the file's (`vend LAST` with
/// `#define LAST ::other_id`, or `vend COLONS ALIAS_ID`), when another invocation stands before
/// it, when a macro spells the qualifier, and when the whole name is in the argument of a macro.
/// Nothing of any of them is edited.
#[test]
fn rq_macro_last_name_without_a_qualifier_of_the_file() {
    let s = macro_last(
        "rq-macro-last-none",
        "#define LAST ::other_id\n#define SPACE vend\n#define WHOLE(x) (x)\ninline int a() { return vend LAST; }\ninline int b() { return SPACE::ALIAS_ID; }\ninline int c() { return WHOLE(vend::ALIAS_ID); }\n#define COLONS ::\n#define NOTHING\ninline int d() { return vend COLONS ALIAS_ID; }\ninline int e() { return vend NOTHING::ALIAS_ID; }",
    );
    let d = dump(&s);
    assert!(s.sites.is_empty(), "{d}");
    let replaced = s.claims().iter().filter(|c| c.stance == Stance::Replace && c.text != "legacy");
    assert_eq!(replaced.count(), 0, "{:#?}", s.claims());
}

/// WP-248 re-check e N2 (E12): H skips implicit and invalid members
/// (`is_synthetic_or_invalid`, §11.2). A class template argument deduction in a
/// root renamed whole (`Case::whole`; π `M`) whose `Box` stays (σ `S`): one violation, `Box`'s.
/// A namespace-scope anonymous union puts implicit members in the namespace:
/// its variable and an `IndirectField` per member, whose unit is the union's
/// (`namespace_scope_unit`). With the union staying (`stay legacy::au`) in a
/// root renamed whole, each of them would break H again for the same unit: one
/// violation, not four (the mutant E12 gives four).
#[test]
fn rq_world_h_skips_implicit_members() {
    let u = one_whole(
        "rq-h-implicit-union",
        &[(
            "a.cpp",
            "namespace legacy { static union { int au; float bu; }; inline int m() { return 1; } }\nint u() { return legacy::au + legacy::m(); }\n",
        )],
        None,
        "stay legacy::au\n",
    );
    assert_eq!(u.h_violations, ["legacy::(anonymous union)"], "{}", dump(&u));
    assert_eq!(u.counters["m4.rq.h_violation"], 1);
    let s = one_whole(
        "rq-h-implicit",
        &[(
            "a.cpp",
            "namespace legacy {\ntemplate <class T> struct Box { Box(T) {} T v{}; };\nint m() { return 2; }\n}\nint u() { legacy::Box b{1}; return b.v; }\n",
        )],
        None,
        "stay legacy::Box\n",
    );
    assert_eq!(s.h_violations, ["legacy::Box"], "{}", dump(&s));
    assert_eq!(s.counters["m4.rq.h_violation"], 1);
}

/// The inv-A1 reproductions (WP-253 item 6) fold `Unwired`, as production does
/// until K6a: a `Mixed` root refuses `stay_not_honoured`, so the round has
/// refusals. Every other K1 case folds `Wired` (`Case.wraps`).
fn unwired(name: &str, files: &[(&str, &str)], mains: &[&str]) -> Vec<Seen> {
    run(&Case {
        name,
        files,
        readonly: None,
        policy: "stay legacy::only()\n",
        mains,
        patch_a: None,
        from: "legacy",
        plants: &[],
        wraps: Wraps::Unwired,
        whole: false,
        decline: &[],
    })
}

/// WP-253 ruling 3 (§11.3 `found_refused`): a found declaration under a refused
/// NESTED opening is `found_refused`, as one under a refused root is. `inner.h`
/// (`namespace sub`) is read inside `r.h`'s root in `a.cpp` and `b.cpp` and at
/// file scope in `c.cpp`: one text nested two ways, so the plan refuses the
/// nested opening (`include_split`) while `r.h`'s root is renamed. `W` is
/// forward-declared there and defined in `m.h`'s renamed root; `u.h`'s
/// `legacy::sub::W` finds the declaration lookup returned, the latest visible
/// one (Kiln's `Qualified` route `found`, WP-4142 `30462365c`; FR1 read the
/// row's entity, the first declaration, and the flag was in `a.cpp`): the
/// definition in `a.cpp` (r.h first) and the forward declaration in `b.cpp`.
/// π is the root's (§11.2), `M` on both sides, so both observers `reroot` and
/// the site is not contested: a refused nested opening inside a renamed root
/// cannot make a contest whose other side is `M`, and one whose other side is
/// `S` needs a stayer in the nested opening, which refuses the root
/// (`rq_refused_nested_stayer_refuses_root`). The label and the flag are the
/// observable: `refused_nested` 1, `refused_roots` 0, `found_refused` in
/// `b.cpp` only.
#[test]
fn rq_found_refused_nested_opening() {
    let files = [
        ("inner.h", "namespace sub {\nclass W;\nclass K {};\n}\n"),
        ("r.h", "#pragma once\nnamespace legacy {\nclass R {};\n#include \"inner.h\"\n}\n"),
        ("m.h", "#pragma once\nnamespace legacy {\nnamespace sub {\nclass W {};\n}\n}\n"),
        ("u.h", "#pragma once\nvoid use(legacy::sub::W &w);\n"),
        (
            "a.cpp",
            "#include \"r.h\"\n#include \"m.h\"\n#include \"u.h\"\nvoid use(legacy::sub::W &) {}\n",
        ),
        ("b.cpp", "#include \"m.h\"\n#include \"r.h\"\n#include \"u.h\"\nlegacy::R rr;\n"),
        ("c.cpp", "#include \"inner.h\"\nsub::K kk;\n"),
    ];
    let seen = many("rq-refused-nested", &files, None, "", &["a.cpp", "b.cpp", "c.cpp"]);
    let d = dumps(&seen);
    let at = |s: &Seen| -> (String, bool) {
        let v: Vec<_> = s.sites.iter().filter(|x| x.path.ends_with(b"/u.h")).collect();
        assert_eq!(v.len(), 1, "{d}");
        (v[0].proposal.clone(), v[0].found_refused)
    };
    assert_eq!(at(&seen[0]), ("reroot".to_owned(), false), "{d}");
    assert_eq!(at(&seen[1]), ("reroot".to_owned(), true), "{d}");
    for s in &seen[..2] {
        assert!(s.refused, "{d}");
        assert_eq!(s.counters["m4.rq.round.refused_nested"], 1, "{d}");
        assert_eq!(s.counters["m4.rq.round.refused_roots"], 0, "{d}");
        assert_eq!(s.refused_nested.len(), 1, "{d}");
        assert!(s.refused_nested[0].path.ends_with(b"/inner.h"), "{d}");
    }
    assert!(!seen[2].refused, "{d}");
    let t = tally(&seen);
    let c: BTreeMap<String, u64> = t.counters().into_iter().map(|c| (c.name, c.value)).collect();
    for (k, v) in [
        ("m4.rq.contested", 0),
        ("m4.rq.contested_refused", 0),
        ("m4.rq.contested_side", 0),
        ("m4.rq.round.refused_tus", 2),
        ("m4.rq.round.refused_nested", 1),
        ("m4.rq.round.refused_roots", 0),
    ] {
        assert_eq!(c[k], v, "{k}: {c:?}\n{d}");
    }
}

/// WP-253 ruling 3, the other side: an entity that stays (`only`, declared only)
/// declared in the nested opening of the shape above and in a kept root. The
/// stayer in the refused nested opening is not covered, so rule H-F refuses
/// `r.h`'s root `stay_not_honoured`; the plan then plans no nested refusal
/// inside it (SF-B2). The round's refusal is the root's, not the nested
/// opening's: `refused_roots` 1, `refused_nested` 0, and the shared site keeps in
/// both observers (no contest).
#[test]
fn rq_refused_nested_stayer_refuses_root() {
    let files = [
        ("inner.h", "namespace sub {\nvoid only();\nclass K {};\n}\n"),
        ("r.h", "#pragma once\nnamespace legacy {\nclass R {};\n#include \"inner.h\"\n}\n"),
        ("k.h", "#pragma once\nnamespace legacy {\nnamespace sub {\nvoid only();\n}\n}\n"),
        ("u.h", "#pragma once\ninline void g() { legacy::sub::only(); }\n"),
        ("a.cpp", "#include \"r.h\"\n#include \"k.h\"\n#include \"u.h\"\n"),
        ("b.cpp", "#include \"k.h\"\n#include \"r.h\"\n#include \"u.h\"\nlegacy::R rr;\n"),
        ("c.cpp", "#include \"inner.h\"\nsub::K kk;\n"),
    ];
    let seen = many("rq-refused-nested-stayer", &files, None, "", &["a.cpp", "b.cpp", "c.cpp"]);
    let d = dumps(&seen);
    for s in &seen[..2] {
        assert!(s.refused, "{d}");
        assert_eq!(s.counters["m4.rq.round.refused_roots"], 1, "{d}");
        assert_eq!(s.counters["m4.rq.round.refused_nested"], 0, "{d}");
        assert!(s.refused_roots[0].path.ends_with(b"/r.h"), "{d}");
        let v: Vec<_> = s.sites.iter().filter(|x| x.path.ends_with(b"/u.h")).collect();
        assert_eq!(v.len(), 1, "{d}");
        assert_eq!(v[0].proposal, "keep", "{d}");
    }
    let t = tally(&seen);
    let c: BTreeMap<String, u64> = t.counters().into_iter().map(|c| (c.name, c.value)).collect();
    for (k, v) in [
        ("m4.rq.contested", 0),
        ("m4.rq.round.refused_nested", 0),
        ("m4.rq.round.refused_roots", 1),
    ] {
        assert_eq!(c[k], v, "{k}: {c:?}\n{d}");
    }
}

/// WP-557 (formerly `rq_contested_refused_round_redeclaration`, inv-A1
/// `repro/r`): `s.h`'s root is `Mixed` (`only` stays by policy) and refused
/// (`Unwired`), while `w.h`'s is renamed. Because `use(W &w)` sits in `s.h` two
/// lines below `class W;`, Kiln WP-5497's complete route for unqualified
/// non-function names reports the lookup-table declaration in `s.h` (`s.h:3`,
/// refused root, π `S`) in BOTH observers regardless of whether `w.h` was
/// included before or after `s.h`. Both observers therefore propose `keep` and
/// the site is uncontested (`m4.rq.contested == 0`), while the refused-round
/// counters still report both TUs and the one refused root.
#[test]
fn rq_same_header_forward_decl_uncontested_on_refused_round() {
    let files = [
        (
            "s.h",
            "#pragma once\nnamespace legacy {\nclass W;\nvoid only();\nvoid use(W &w);\n} // namespace legacy\n",
        ),
        (
            "w.h",
            "#pragma once\nnamespace legacy {\nclass W {\npublic:\n  int x = 0;\n};\n} // namespace legacy\n",
        ),
        (
            "a.cpp",
            "#include \"w.h\"\n#include \"s.h\"\nnamespace legacy { void use(W &w) { w.x = 1; } }\n",
        ),
        (
            "b.cpp",
            "#include \"s.h\"\n#include \"w.h\"\nint g() { legacy::W w; legacy::use(w); return w.x; }\n",
        ),
    ];
    let seen = unwired("rq-same-header-fwd-uncontested", &files, &["a.cpp", "b.cpp"]);
    let d = dumps(&seen);
    let at = |s: &Seen| -> RowView {
        let r: Vec<&RowView> =
            s.rows.iter().filter(|r| r.file == "s.h" && r.line == 5 && r.text == "W").collect();
        assert_eq!(r.len(), 1, "{d}");
        r[0].clone()
    };
    let r0 = at(&seen[0]);
    let r1 = at(&seen[1]);
    assert_eq!(r0.proposal_text, "keep", "{d}");
    assert_eq!(r1.proposal_text, "keep", "{d}");
    assert!(r0.facts.contains("s.h:3"), "a.cpp must find s.h:3: {}\n{d}", r0.facts);
    assert!(r1.facts.contains("s.h:3"), "b.cpp must find s.h:3: {}\n{d}", r1.facts);
    for s in &seen {
        assert!(s.refused, "{d}");
        assert_eq!(s.counters["m4.rq.round.refused_tus"], 1, "{d}");
        assert_eq!(s.counters["m4.rq.round.refused_roots"], 1, "{d}");
        // H is not checked at a refused root.
        assert!(s.h_violations.is_empty(), "{d}");
    }
    let t = tally(&seen);
    let c: BTreeMap<String, u64> = t.counters().into_iter().map(|c| (c.name, c.value)).collect();
    for (k, v) in [
        ("m4.rq.contested", 0),
        ("m4.rq.contested_refused", 0),
        ("m4.rq.contested_h", 0),
        ("m4.rq.contested_side", 0),
        ("m4.rq.contested_split", 0),
        ("m4.rq.round.refused_tus", 2),
        ("m4.rq.round.refused_roots", 1),
    ] {
        assert_eq!(c[k], v, "{k}: {c:?}\n{d}");
    }
}

/// WP-253 item 6 / WP-557 (§11.3 `contested_refused`; design 195-Ka §3.3):
/// `s.h`'s root is `Mixed` (`only` stays by policy) and refused (`Unwired`);
/// `w.h`'s is renamed. A third header `u.h` (`void use(W &w);`) is included
/// after `s.h` and `w.h` in opposite orders across `a.cpp` and `b.cpp`, so
/// unqualified lookup of `W` in `u.h` finds the latest visible declaration:
/// `s.h:3` (refused root, π `S`: `spell_s legacy`) in `a.cpp` (`w.h` then
/// `s.h`), and `w.h:3` (renamed root, π `M`, like `u.h` itself: `keep`) in
/// `b.cpp` (`s.h` then `w.h`). One entity on two sides, and the contest is the refused round's:
/// `contested_refused == 1`, not `contested_side`.
#[test]
fn rq_contested_refused_round_redeclaration() {
    let files = [
        (
            "s.h",
            "#pragma once\nnamespace legacy {\nclass W;\nvoid only();\n} // namespace legacy\n",
        ),
        (
            "w.h",
            "#pragma once\nnamespace legacy {\nclass W {\npublic:\n  int x = 0;\n};\n} // namespace legacy\n",
        ),
        ("u.h", "#pragma once\nnamespace legacy {\nvoid use(W &w);\n} // namespace legacy\n"),
        (
            "a.cpp",
            "#include \"w.h\"\n#include \"s.h\"\n#include \"u.h\"\nnamespace legacy { void use(W &w) { w.x = 1; } }\n",
        ),
        (
            "b.cpp",
            "#include \"s.h\"\n#include \"w.h\"\n#include \"u.h\"\nint g() { legacy::W w; legacy::use(w); return w.x; }\n",
        ),
    ];
    let seen = unwired("rq-contested-refused", &files, &["a.cpp", "b.cpp"]);
    let d = dumps(&seen);
    let at = |s: &Seen| -> RowView {
        let r: Vec<&RowView> =
            s.rows.iter().filter(|r| r.file == "u.h" && r.line == 3 && r.text == "W").collect();
        assert_eq!(r.len(), 1, "{d}");
        r[0].clone()
    };
    let r0 = at(&seen[0]);
    let r1 = at(&seen[1]);
    assert!(r0.facts.contains("s.h:3"), "a.cpp must find s.h:3: {}\n{d}", r0.facts);
    assert!(r1.facts.contains("w.h:3"), "b.cpp must find w.h:3: {}\n{d}", r1.facts);
    assert_ne!(r0.facts, r1.facts, "{d}");
    assert_eq!(r0.proposal_text, "spell_s legacy", "{d}");
    assert_eq!(r1.proposal_text, "keep", "{d}");
    for s in &seen {
        assert!(s.refused, "{d}");
        assert_eq!(s.counters["m4.rq.round.refused_tus"], 1, "{d}");
        assert_eq!(s.counters["m4.rq.round.refused_roots"], 1, "{d}");
        // H is not checked at a refused root.
        assert!(s.h_violations.is_empty(), "{d}");
    }
    let t = tally(&seen);
    let c: BTreeMap<String, u64> = t.counters().into_iter().map(|c| (c.name, c.value)).collect();
    for (k, v) in [
        ("m4.rq.contested", 1),
        ("m4.rq.contested_refused", 1),
        ("m4.rq.contested_h", 0),
        ("m4.rq.contested_side", 0),
        ("m4.rq.contested_split", 0),
        ("m4.rq.round.refused_tus", 2),
        ("m4.rq.round.refused_roots", 1),
    ] {
        assert_eq!(c[k], v, "{k}: {c:?}\n{d}");
    }
}

/// WP-253 item 6, inv-A1 `repro/n` (RQ-14; design 195-Ka §3.2): `s.h`'s root is
/// `Mixed` (refused), `m.h`'s is renamed, and the two observers include them in
/// opposite orders. Before RQ-14 the leader `legacy` of `legacy::W *pw();` took
/// π of the first opening and was contested on this round and on the
/// refusal-free one after it; now it is a `Prefix`, and the anchor `W` (renamed
/// root, π `M`) proposes `reroot` in both (clang accepts `acme::W` only).
#[test]
fn rq_row_names_namespace_mixed_and_all_movers() {
    let files = [
        ("m.h", "#pragma once\nnamespace legacy {\nclass W {};\n} // namespace legacy\n"),
        (
            "s.h",
            "#pragma once\nnamespace legacy {\nvoid only();\nclass K {};\n} // namespace legacy\n",
        ),
        ("u.h", "#pragma once\nlegacy::W *pw();\n"),
        (
            "a.cpp",
            "#include \"s.h\"\n#include \"m.h\"\n#include \"u.h\"\nlegacy::W *pw() { return nullptr; }\n",
        ),
        ("b.cpp", "#include \"m.h\"\n#include \"s.h\"\n#include \"u.h\"\nlegacy::K k;\n"),
    ];
    let seen = unwired("rq-ns-mixed-movers", &files, &["a.cpp", "b.cpp"]);
    let d = dumps(&seen);
    for s in &seen {
        assert!(s.refused, "{d}");
        let rows: Vec<&RowView> = s.rows.iter().filter(|r| r.file == "u.h").collect();
        assert_eq!(rows.len(), 2, "{d}");
        assert_eq!((rows[0].text.as_str(), rows[0].proposal), ("legacy", Proposal::Prefix), "{d}");
        assert_eq!(rows[1].proposal_text, "reroot", "{d}");
    }
    let t = tally(&seen);
    assert_eq!((t.shared(), t.contested()), (1, 0), "{t:?}\n{d}");
}

// ---------------------------------------------------------------------------
// WP-253 fix round 1 (design 253r): P0 walks the route (RQ-15..RQ-18).

/// Design 253r §6, review-253 F1 (clang 19, both shapes), 253r2 §8: a component
/// Kiln found through a using-directive in a qualified lookup is walked through
/// its `Qualified` route's directive step (Kiln WP-4142, `30462365c`,
/// `9f5a5fbc0`; FR1 made it `unseen`), never `keep`. Shape 1: `legacy::f(1)`
/// finds `x::f(int)` through `namespace legacy { using namespace x; }` in a
/// moving opening, with a read-only `legacy { using namespace y; }` holding
/// `y::f(long)` (`keep` rebinds the call silently): the selected route's
/// directive needs `M`, so `reroot` (`acme::f(1)` binds `x::f(int)`). Shape 2:
/// the PREFIX component `legacy::a` of `legacy::a::f()` finds `x::a` through the
/// directive (`keep` dangles): `reroot` too.
#[test]
fn rq_name_anchor_found_through_qualified_using_directive() {
    let files = [
        (
            "dep/d.h",
            "#pragma once\nnamespace y { inline int f(long) { return 2; } }\nnamespace legacy { using namespace y; }\n",
        ),
        (
            "own.h",
            "#pragma once\nnamespace x { inline int f(int) { return 1; } }\nnamespace legacy { using namespace x; inline int keepme() { return 0; } }\n",
        ),
        ("a.cpp", "#include \"dep/d.h\"\n#include \"own.h\"\nint u() { return legacy::f(1); }\n"),
    ];
    let s = one("rq-udir-q1", &files, Some("dep"), "");
    let d = dump(&s);
    let f = s.row(3, "legacy::f");
    assert!(f.facts.ends_with("udir=x"), "{d}");
    assert_eq!((f.proposal_text.as_str(), f.class, f.site), ("reroot", RowClass::N, true), "{d}");
    assert_eq!(s.counters.get("m4.rq.p0.n.unseen"), None, "{d}");
    let files = [(
        "a.cpp",
        "namespace x { namespace a { inline int f() { return 1; } } }\nnamespace legacy { using namespace x; inline int k() { return 0; } }\nint u() { return legacy::a::f(); }\n",
    )];
    let s = one("rq-udir-q2", &files, None, "");
    let d = dump(&s);
    let a = s.row(3, "legacy::a");
    assert!(a.facts.ends_with("udir=x"), "{d}");
    assert_eq!(a.proposal, Proposal::Prefix, "{d}");
    let f = s.row(3, "legacy::a::f");
    assert!(f.facts.ends_with("udir=-"), "{d}");
    assert_eq!((f.proposal_text.as_str(), f.class, f.site), ("reroot", RowClass::N, true), "{d}");
}

/// Design 253r §6 (proof `p6`): `legacy::f(1)` finds the owned `legacy::f(int)`
/// directly (no directive on its route: Kiln sets no `using_directive`), with a
/// read-only directive to `y` (`f(long)`) behind it in `legacy`: `reroot`
/// (clang 19: `acme::f(1)` binds `f(int)`; `keep` binds `y::f(long)`).
#[test]
fn rq_route_direct_hides_directive_reroot() {
    let files = [
        (
            "dep/d.h",
            "#pragma once\nnamespace y { inline int f(long) { return 2; } }\nnamespace legacy { using namespace y; }\n",
        ),
        (
            "a.cpp",
            "#include \"dep/d.h\"\nnamespace legacy { inline int f(int) { return 1; } }\nint u() { return legacy::f(1); }\n",
        ),
    ];
    let s = one("rq-direct-hides-udir", &files, Some("dep"), "");
    let d = dump(&s);
    let f = s.row(3, "legacy::f");
    assert!(f.facts.ends_with("udir=-"), "{d}");
    assert_eq!(f.proposal_text, "reroot", "{d}");
}

/// Design 253r §6, review-253 F6 (proof `p7`): `namespace NA = legacy::a;` at
/// file scope, `legacy::a` opened twice (`ka` stays, `ga` moves). The alias is a
/// step: `NA` (`Out`) denotes, as written, a target through the root's name
/// (`S`), so `NA::ka()` keeps and `NA::ga()` is spelled directly,
/// `spell_m legacy::a` (clang 19 accepts `NA::ka() + acme::a::ga()`). The alias
/// rows and the alias's target (`legacy::a`, a name with no anchor and no `need`)
/// are `Prefix`.
#[test]
fn rq_alias_split_target_respells_mover() {
    let files = [(
        "a.cpp",
        "namespace legacy::a { inline int ka() { return 0; } }\nnamespace legacy::a { inline int ga() { return 1; } }\nnamespace NA = legacy::a;\nint u() { return NA::ka() + NA::ga(); }\n",
    )];
    let s = one("rq-alias-split", &files, None, "stay legacy::a::ka()\n");
    let d = dump(&s);
    assert_eq!(s.side("legacy::a::ka()", 1), Side::S, "{d}");
    assert_eq!(s.side("legacy::a::ga()", 2), Side::M, "{d}");
    assert_eq!(s.row(4, "NA::ka").proposal_text, "keep", "{d}");
    let ga = s.row(4, "NA::ga");
    assert_eq!((ga.proposal_text.as_str(), ga.class), ("spell_m legacy::a", RowClass::N), "{d}");
    let na: Vec<&RowView> = s.rows.iter().filter(|r| r.line == 4 && r.text == "NA").collect();
    assert_eq!(na.len(), 2, "{d}");
    assert!(na.iter().all(|r| r.proposal == Proposal::Prefix && !r.site), "{d}");
    for text in ["legacy", "legacy::a"] {
        assert_eq!(s.row(3, text).proposal, Proposal::Prefix, "{text}: {d}");
    }
}

/// Design 253r §6 (proof `p11`), 253r2 §8: an alias in a moving opening with a
/// relative target, `L = a`. Its target `a` has a route set (Kiln K-g, WP-4163
/// `3d7493648`), so `L` denotes `M`: `L` needs `M`, `g` needs `M`: `reroot`
/// (clang 19 accepts `acme::L::g()`). Before K-g, `a` was an exposed step from
/// `M` and the name `unseen` (`step_multi`, passed through `denotes`). Variant: `L2 = ::legacy::a` is rooted, and its target is
/// respelled because nothing in `a` stays, so it denotes `M` as well: `reroot`.
#[test]
fn rq_alias_in_moving_opening_reroots() {
    let files = [(
        "a.cpp",
        "namespace legacy { namespace a { inline int g() { return 1; } } namespace L = a; namespace L2 = ::legacy::a; }\nint u() { return legacy::L::g(); }\nint v() { return legacy::L2::g(); }\n",
    )];
    let s = one("rq-alias-moving", &files, None, "");
    let d = dump(&s);
    assert_eq!(s.row(2, "legacy::L").proposal, Proposal::Prefix, "{d}");
    let g = s.row(2, "legacy::L::g");
    assert_eq!((g.proposal_text.as_str(), g.unseen), ("reroot", None), "{d}");
    assert_eq!(s.row(3, "legacy::L2::g").proposal_text, "reroot", "{d}");
}

/// Design 253r §6 (mutant W7): a block-scope alias is a step, not the anchor, so
/// the name is class N at its anchor `ga` (as an anchor, the local alias would
/// make it class L with no site): `D::ga()` with `namespace D = legacy::a;` in a
/// function at file scope is `keep`, because `D` names the movers' view.
#[test]
fn rq_alias_block_scope_tail_mover() {
    let files = [(
        "a.cpp",
        "namespace legacy::a { inline int ga() { return 1; } }\nint u() {\nnamespace D = legacy::a;\nreturn D::ga();\n}\n",
    )];
    let s = one("rq-alias-block", &files, None, "");
    let d = dump(&s);
    assert_eq!(s.row(4, "D").proposal, Proposal::Prefix, "{d}");
    let ga = s.row(4, "D::ga");
    assert_eq!((ga.proposal_text.as_str(), ga.class, ga.site), ("keep", RowClass::N, true), "{d}");
}

/// Design 253r §3, review-253 F4 (the libc++ ABI-namespace shape): `lib.h`
/// chooses `inline namespace v1` or `v2` by a macro the unit defines; shared
/// `u.h` writes `legacy::f()`. Both units `reroot` (clang 19: `acme::f()`
/// compiles in both): not contested.
#[test]
fn rq_contest_inline_namespace_per_unit() {
    let files = [
        (
            "lib.h",
            "#pragma once\nnamespace legacy {\n#ifdef USE_V2\ninline namespace v2 { inline int f() { return 2; } }\n#else\ninline namespace v1 { inline int f() { return 1; } }\n#endif\n}\n",
        ),
        ("u.h", "#pragma once\ninline int u() { return legacy::f(); }\n"),
        ("a.cpp", "#include \"lib.h\"\n#include \"u.h\"\nint a() { return u(); }\n"),
        (
            "b.cpp",
            "#define USE_V2\n#include \"lib.h\"\n#include \"u.h\"\nint b() { return u(); }\n",
        ),
    ];
    let seen = many("rq-inline-per-unit", &files, None, "", &["a.cpp", "b.cpp"]);
    let d = dumps(&seen);
    for s in &seen {
        assert_eq!(s.row(2, "legacy::f").proposal_text, "reroot", "{d}");
    }
    let t = tally(&seen);
    assert_eq!((t.shared(), t.contested()), (1, 0), "{t:?}\n{d}");
}

/// Design 253r §3, RQ-18 (proof `p10`, mutant W9): an unqualified `f()` in a
/// staying opening finds `legacy::v1::f` in one unit and `legacy::v2::f` in the
/// other (inline namespaces chosen per unit), both moving: each spells toward
/// `M`, and the key drops the inline component, so both write `acme::f` (clang
/// 19: `acme::f()` compiles in both, `acme::v1::f()` not under `USE_V2`): the
/// views differ, the keys do not, nothing is contested.
#[test]
fn rq_contest_inline_namespace_unqualified() {
    let files = [
        (
            "lib.h",
            "#pragma once\nnamespace legacy {\n#ifdef USE_V2\ninline namespace v2 { inline int f() { return 2; } }\n#else\ninline namespace v1 { inline int f() { return 1; } }\n#endif\n}\n",
        ),
        ("u.h", "#pragma once\nnamespace legacy { inline int u() { return f(); } }\n"),
        ("a.cpp", "#include \"lib.h\"\n#include \"u.h\"\nint a() { return legacy::u(); }\n"),
        (
            "b.cpp",
            "#define USE_V2\n#include \"lib.h\"\n#include \"u.h\"\nint b() { return legacy::u(); }\n",
        ),
    ];
    let seen = many("rq-inline-unqual", &files, None, "stay legacy::u\n", &["a.cpp", "b.cpp"]);
    let d = dumps(&seen);
    for (s, view) in seen.iter().zip(["legacy::v1", "legacy::v2"]) {
        let f = s.row(2, "f");
        assert_eq!((f.proposal_text.as_str(), f.view.as_str()), ("spell_m legacy", view), "{d}");
    }
    let t = tally(&seen);
    assert_eq!((t.shared(), t.contested()), (1, 0), "{t:?}\n{d}");
}

/// Design 253r §3 (proof `p13`): a real disagreement stays one. `v1`'s opening
/// is owned and moves; `v2`'s is a read-only dependency's (`S`). Shared `u.h`'s
/// `legacy::f()` is `reroot` in one unit and `keep` in the other (clang 19: each
/// image compiles only in its own unit): contested, and the walks demanded `M`
/// and `S`: `contested_split`.
#[test]
fn rq_contest_inline_namespace_true_split() {
    let files = [
        (
            "dep/v2.h",
            "#pragma once\nnamespace legacy { inline namespace v2 { inline int f() { return 2; } } }\n",
        ),
        (
            "lib.h",
            "#pragma once\n#ifdef USE_V2\n#include \"dep/v2.h\"\n#else\nnamespace legacy { inline namespace v1 { inline int f() { return 1; } } }\n#endif\n",
        ),
        ("u.h", "#pragma once\ninline int u() { return legacy::f(); }\n"),
        ("a.cpp", "#include \"lib.h\"\n#include \"u.h\"\nint a() { return u(); }\n"),
        (
            "b.cpp",
            "#define USE_V2\n#include \"lib.h\"\n#include \"u.h\"\nint b() { return u(); }\n",
        ),
    ];
    let seen = many("rq-inline-split", &files, Some("dep"), "", &["a.cpp", "b.cpp"]);
    let d = dumps(&seen);
    assert_eq!(seen[0].row(2, "legacy::f").proposal_text, "reroot", "{d}");
    assert_eq!(seen[1].row(2, "legacy::f").proposal_text, "keep", "{d}");
    let t = tally(&seen);
    assert_eq!(
        (t.contested(), t.contested_side(), t.contested_unseen(), t.contested_split()),
        (1, 0, 0, 1),
        "{t:?}\n{d}"
    );
}

/// WP-253 FR1 ruling 2: for contests, `Out` counts as a demanded side. One
/// shared header's unqualified `f()` finds a global `f` in one unit (`need(Out)`,
/// `keep`) and a mover through a file-scope `using namespace legacy;` in the
/// other (`need(M)`, `spell_m legacy`): the contest is `contested_split`, not a
/// contest of no kind. The directive is in a macro body (WP-305: kept, walked
/// as written; a plain one, all moving, is retargeted and both observers keep).
#[test]
fn rq_contest_out_vs_m_is_split() {
    let files = [
        ("g.h", "#pragma once\ninline int f() { return 0; }\n"),
        (
            "legacy.h",
            "#pragma once\nnamespace legacy { inline int f() { return 1; } }\n#define UL using namespace legacy;\nUL\n",
        ),
        ("u.h", "#pragma once\ninline int u() { return f(); }\n"),
        ("a.cpp", "#include \"g.h\"\n#include \"u.h\"\nint a() { return u(); }\n"),
        ("b.cpp", "#include \"legacy.h\"\n#include \"u.h\"\nint b() { return u(); }\n"),
    ];
    let seen = many("rq-out-vs-m", &files, Some("dep"), "", &["a.cpp", "b.cpp"]);
    let d = dumps(&seen);
    assert_eq!(seen[0].row(2, "f").proposal_text, "keep", "{d}");
    assert_eq!(seen[1].row(2, "f").proposal_text, "spell_m legacy", "{d}");
    let t = tally(&seen);
    assert_eq!(
        (
            t.contested(),
            t.contested_h(),
            t.contested_side(),
            t.contested_unseen(),
            t.contested_split()
        ),
        (1, 0, 0, 0, 1),
        "{t:?}\n{d}"
    );
}

/// Review-253 F2 (ruling 3, §11.3 `found_refused`): a found declaration in a
/// nested opening inside an `extern "C++"` block of a REFUSED root is
/// `found_refused`: the walk up passes linkage blocks to the root. repro/r with
/// `sub` in the block, folded `Unwired` (clang 19 accepts both orders): the
/// contest is `contested_refused`, not `contested_side`. The contested site is
/// `u.h`'s `sub::W`, read last in both units: Kiln's `Qualified` route finds
/// the latest visible declaration (WP-4142 `30462365c`), the one in the
/// linkage block in `a.cpp` and `w.h`'s definition in `b.cpp`. (FR1's site, in
/// `s.h`, read the row's entity, the first declaration; with Kiln's `found`
/// both units find `s.h`'s own declaration there and it is not contested.)
#[test]
fn rq_contested_refused_through_linkage_block() {
    let files = [
        (
            "s.h",
            "#pragma once\nnamespace legacy {\nextern \"C++\" { namespace sub { class W; } }\nvoid only();\nvoid use(sub::W &w);\n} // namespace legacy\n",
        ),
        (
            "w.h",
            "#pragma once\nnamespace legacy {\nnamespace sub {\nclass W {\npublic:\n  int x = 0;\n};\n}\n} // namespace legacy\n",
        ),
        ("u.h", "#pragma once\nnamespace legacy {\nvoid use2(sub::W &w);\n}\n"),
        (
            "a.cpp",
            "#include \"w.h\"\n#include \"s.h\"\n#include \"u.h\"\nnamespace legacy { void use(sub::W &w) { w.x = 1; } }\n",
        ),
        (
            "b.cpp",
            "#include \"s.h\"\n#include \"w.h\"\n#include \"u.h\"\nint g() { legacy::sub::W w; legacy::use(w); return w.x; }\n",
        ),
    ];
    let seen = unwired("rq-refused-linkage", &files, &["a.cpp", "b.cpp"]);
    let d = dumps(&seen);
    assert!(seen.iter().all(|s| s.refused), "{d}");
    let t = tally(&seen);
    assert_eq!(
        (t.contested(), t.contested_refused(), t.contested_side(), t.contested_split()),
        (1, 1, 0, 0),
        "{t:?}\n{d}"
    );
}

/// Review-253 F3 O1 (`m4.rq.x.body_sites`, design 195-Ka §4): a READ-ONLY
/// macro whose body spells `::legacy::f()` is no body site: K2 never edits a
/// read-only file.
#[test]
fn rq_x_body_site_readonly_macro_is_none() {
    let files = [
        ("own.h", "#pragma once\nnamespace legacy { inline int f() { return 1; } }\n"),
        ("dep/m.h", "#pragma once\n#define CALLF() ::legacy::f()\n"),
        ("a.cpp", "#include \"own.h\"\n#include \"dep/m.h\"\nint a() { return CALLF(); }\n"),
    ];
    let s = one("rq-body-ro", &files, Some("dep"), "");
    let d = dump(&s);
    assert!(s.survey_error.is_none(), "{d}");
    let f: Vec<&RowView> =
        s.rows.iter().filter(|r| r.line == 3 && r.role == "expr" && r.text == "<macro>").collect();
    assert_eq!(f.len(), 1, "{d}");
    assert_eq!((f[0].class, f[0].proposal), (RowClass::X, Proposal::Reroot), "{d}");
    assert_eq!(s.body_sites.len(), 0, "{:?}\n{d}", s.body_sites);
}

/// Review-253 F3 O2 (§11.3 `found_refused`): a site is `found_refused` when ANY
/// of its found declarations lies in a refused opening. A dependent
/// `legacy::sub::f(t)` in `u.h` finds `f(int)` in a refused nested opening
/// (`inner.h`, read inside `r.h`'s root and at file scope) and `f(long)` in
/// `m.h`'s renamed root; both are `M` (a refused nested opening keeps its root's
/// π), so the name is `reroot`, and the site is `found_refused`.
#[test]
fn rq_found_refused_any_of_two() {
    let files = [
        ("inner.h", "namespace sub {\nclass K {};\ninline void f(int) {}\n}\n"),
        ("r.h", "#pragma once\nnamespace legacy {\nclass R {};\n#include \"inner.h\"\n}\n"),
        (
            "m.h",
            "#pragma once\nnamespace legacy {\nnamespace sub {\ninline void f(long) {}\n}\n}\n",
        ),
        ("u.h", "#pragma once\ntemplate <class T> void use(T t) { legacy::sub::f(t); }\n"),
        ("a.cpp", "#include \"r.h\"\n#include \"m.h\"\n#include \"u.h\"\nlegacy::R rr;\n"),
        ("b.cpp", "#include \"m.h\"\n#include \"r.h\"\nlegacy::R rb;\n"),
        ("c.cpp", "#include \"inner.h\"\nsub::K kk;\n"),
    ];
    let seen = many("rq-refused-any", &files, None, "", &["a.cpp", "b.cpp", "c.cpp"]);
    let d = dumps(&seen);
    let s = &seen[0];
    assert!(s.refused, "{d}");
    assert_eq!(s.refused_nested.len(), 1, "{d}");
    let f = s.row(2, "legacy::sub::f");
    assert!(f.facts.contains("f(int)") && f.facts.contains("f(long)"), "{d}");
    let v: Vec<_> = s.sites.iter().filter(|x| x.path.ends_with(b"/u.h")).collect();
    assert_eq!(v.len(), 1, "{d}");
    assert_eq!(v[0].found.len(), 2, "{d}");
    assert_eq!(v[0].proposal, "reroot", "{d}");
    assert!(v[0].found_refused, "{d}");
}

/// Review-253 F3 O3 (RQ-14, §11.3): a name whose terminal is a base specifier is
/// class D though its anchor is an earlier component: `struct D :
/// legacy::C::Inner {}` has its anchor at `C`, and `Inner` (the base, a `Tail`)
/// makes the name declarative.
#[test]
fn rq_row_class_d_base_anchor_earlier() {
    let files = [(
        "a.cpp",
        "namespace legacy { struct C { struct Inner {}; }; }\nstruct D : legacy::C::Inner {};\n",
    )];
    let s = one("rq-d-base", &files, None, "");
    let d = dump(&s);
    assert_eq!(s.row(2, "legacy::C::Inner").role, "base", "{d}");
    assert_eq!(
        name_rows(&s, 2, &["legacy", "legacy::C", "legacy::C::Inner"]),
        [
            ("prefix", RowClass::N, false),
            ("reroot", RowClass::D, true),
            ("tail", RowClass::L, false)
        ],
        "{d}"
    );
}

/// Review-253 F3 O3, the same for a specialisation target: `template <> struct
/// legacy::C::X<int> {};` has its anchor at `C`, and the target `X` makes the
/// name class D.
#[test]
fn rq_row_class_d_spec_target_anchor_earlier() {
    let files = [(
        "a.cpp",
        "namespace legacy { struct C { template <class T> struct X {}; }; }\ntemplate <> struct legacy::C::X<int> {};\n",
    )];
    let s = one("rq-d-spec", &files, None, "");
    let d = dump(&s);
    assert_eq!(s.row(2, "legacy::C::X").role, "spec-target", "{d}");
    let c = s.row(2, "legacy::C");
    assert_eq!((c.proposal_text.as_str(), c.class, c.site), ("reroot", RowClass::D, true), "{d}");
}

/// Review-253 F5 (design 253r §3, the A2 invariant): a waived unplanned refusal
/// leaves its root unclaimed (π `S`, H unchecked) as a refused root is, while
/// `refused_tus` stays 0. Its contest is `contested_side`, so the round is not
/// refusal-free: the tally says so (`m4.rq.round.unplanned_waived`). `a.cpp`
/// forward-declares `W` in its waived root after `w.h`, so `u.h`'s
/// `legacy::W` finds that declaration there (Kiln's `Qualified` route `found`
/// is the latest visible declaration, WP-4142 `30462365c`; FR1 read the row's
/// entity, the first, and had the forward declaration first).
#[test]
fn rq_waived_root_contest_not_refusal_free() {
    fn member_macro_body(part: &mut FileBasisPart) {
        let b = &mut part.blocks[0];
        let lo = b.body_lo + 1;
        b.refusals = vec![BlockRefusal {
            lo,
            hi: lo + 1,
            kind: BlockRefusalKind::MacroBody,
            pins: Vec::new(),
        }];
    }
    let files = [
        ("w.h", "#pragma once\nnamespace legacy {\nclass W {\npublic:\n  int x = 0;\n};\n}\n"),
        ("u.h", "#pragma once\nvoid use(legacy::W &w);\n"),
        (
            "a.cpp",
            "#include \"w.h\"\nnamespace legacy {\nclass W;\ninline int only() { return 1; }\n}\n#include \"u.h\"\nvoid use(legacy::W &) {}\n",
        ),
        (
            "b.cpp",
            "#include \"w.h\"\n#include \"u.h\"\nint g() { legacy::W w; use(w); return w.x; }\n",
        ),
    ];
    let seen = run(&Case {
        name: "rq-waived-contest",
        files: &files,
        readonly: None,
        policy: "",
        mains: &["a.cpp", "b.cpp"],
        patch_a: Some(member_macro_body),
        from: "legacy",
        plants: &[],
        wraps: Wraps::Wired,
        whole: false,
        decline: &[],
    });
    let d = dumps(&seen);
    assert!(seen.iter().all(|s| !s.refused), "{d}");
    assert_eq!(seen[0].counters["m4.rq.unplanned_waived"], 1, "{d}");
    let t = tally(&seen);
    assert_eq!((t.contested(), t.contested_side()), (1, 1), "{t:?}\n{d}");
    let c: BTreeMap<String, u64> = t.counters().into_iter().map(|c| (c.name, c.value)).collect();
    assert_eq!(c["m4.rq.round.refused_tus"], 0, "{c:?}");
    assert_eq!(c["m4.rq.round.unplanned_waived"], 1, "{c:?}");
}

/// WP-253 FR1 variant probes of the bug class "a declaration on the route whose
/// placement P0 does not read" (design 253r §2.2): a using-shadow in a staying
/// opening (`keep`; its own using-declarator `reroot`); an alias in a staying
/// opening with a relative target (`spell_m`: it denotes `S`); a chain of two
/// aliases in a moving opening (`reroot`; `unseen` before Kiln K-g, design 253r2
/// §3); an unqualified name through a directive on the holder's side (`keep`);
/// a global name whose prefix component was found through a directive in a
/// moving opening (`reroot`, its `Qualified` route's step, Kiln WP-4142; FR1:
/// `unseen`); a block-scope directive (`Out`: the walk goes on); the implicit
/// directive of an unnamed namespace (transparent: `reroot`); an alias in the
/// root to a namespace outside it (`reroot`); a leader alias outside the root
/// (`keep`); an unqualified using-shadow in a staying opening (`keep`); an alias
/// in a moving opening to a namespace opened on both sides (`spell_s` to the
/// stayer, `reroot` to the mover; `unseen` before Kiln K-g). The edits were
/// checked with clang 19.
#[test]
fn rq_walk_route_declaration_variants() {
    type Want = (u32, &'static str, &'static str);
    let cases: &[(&str, &str, &str, &[Want])] = &[
        (
            "v1-shadow-staying",
            "namespace legacy::b { inline int g() { return 1; } }\nnamespace legacy { using legacy::b::g; inline int s() { return 0; } }\nint u() { return legacy::g(); }\n",
            "stay legacy::s\nstay legacy::g\n",
            &[(3, "legacy::g", "keep"), (2, "legacy::b::g", "reroot")],
        ),
        (
            "v2-alias-staying-relative",
            "namespace legacy { namespace a { inline int g() { return 1; } } }\nnamespace legacy { namespace L = a; inline int s() { return 0; } }\nint u() { return legacy::L::g(); }\n",
            "stay legacy::s\nstay legacy::L\n",
            // `L` stays, and its target is respelled.
            &[(3, "legacy::L::g", "keep")],
        ),
        (
            "v3-alias-chain",
            "namespace legacy { namespace a { inline int g() { return 1; } } namespace L1 = a; namespace L2 = L1; }\nint u() { return legacy::L2::g(); }\n",
            "",
            // `L1 = a`: its target has a route set (Kiln K-g, WP-4163): `reroot`
            // (`unseen` before, an exposed target step from `M`, 253r2 §3).
            &[(2, "legacy::L2::g", "reroot")],
        ),
        (
            "v5-unqual-udir-same-side",
            "namespace legacy { namespace det { inline int g() { return 1; } } using namespace det; inline int w() { return g(); } }\nint u() { return legacy::w(); }\n",
            "",
            &[(1, "g", "keep")],
        ),
        (
            "v7-global-prefix-udir",
            "namespace x { namespace a { inline int f() { return 1; } } }\nnamespace legacy { using namespace x; inline int k() { return 0; } }\nint u() { return ::legacy::a::f(); }\n",
            "",
            // The `Qualified` route of `a` has the moving directive as a step
            // (Kiln WP-4142): `W(S)` dies at it, `W(M)` holds: `reroot` (FR1:
            // `unseen`).
            &[(3, "::legacy::a::f", "reroot")],
        ),
        (
            "v8-block-udir",
            "namespace legacy { inline int f() { return 1; } }\nint u() { using namespace legacy; return f(); }\n",
            "",
            // WP-305 (U1): everything it reaches moves, retargeted: `keep`.
            &[(2, "f", "keep")],
        ),
        (
            "v8m-block-udir-macro",
            "#define UL using namespace legacy;\nnamespace legacy { inline int f() { return 1; } }\nint u() { UL return f(); }\n",
            "",
            // In a macro body U1 keeps it, walked as written.
            &[(3, "f", "spell_m legacy")],
        ),
        (
            "v13-unnamed",
            "namespace legacy { namespace { inline int f() { return 1; } } }\nint u() { return legacy::f(); }\n",
            "",
            &[(2, "legacy::f", "reroot")],
        ),
        (
            "v15-alias-out-target",
            "namespace other { inline int h() { return 1; } }\nnamespace legacy { namespace X = ::other; }\nint u() { return legacy::X::h(); }\n",
            "",
            &[(3, "legacy::X::h", "reroot")],
        ),
        (
            "v16-leader-alias-out",
            "namespace other { inline int h() { return 1; } }\nnamespace legacy { inline int k() { return 0; } }\nnamespace O = other;\nint u() { return O::h() + legacy::k(); }\n",
            "",
            &[(4, "O::h", "keep")],
        ),
        (
            "v17-shadow-of-moving-in-staying-unqual",
            "namespace legacy::b { inline int g() { return 1; } }\nnamespace legacy { using b::g; inline int s() { return g(); } }\n",
            "stay legacy::s\n",
            &[(2, "g", "keep")],
        ),
        (
            "v18-alias-to-staying-ns-member-moves",
            "namespace legacy { namespace a { inline int ka() { return 0; } } }\nnamespace legacy { namespace a { inline int ga() { return 1; } } namespace L = a; }\nint u() { return legacy::L::ka() + legacy::L::ga(); }\n",
            "stay legacy::a::ka\n",
            // `L = a` in a moving opening, `a` read from its route set (Kiln
            // K-g, WP-4163; `unseen` before).
            &[(3, "legacy::L::ka", "spell_s legacy::a"), (3, "legacy::L::ga", "reroot")],
        ),
    ];
    let mut bad = Vec::new();
    for &(name, text, policy, wants) in cases {
        let files = [("a.cpp", text)];
        let s = one(name, &files, None, policy);
        let d = dump(&s);
        assert!(s.h_violations.is_empty(), "{name}: {d}");
        for &(line, t, want) in wants {
            let got = s.row(line, t).proposal_text.clone();
            if got != want {
                bad.push(format!("{name}: {t} => {got} (want {want})\n{d}"));
            }
        }
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

/// Design 253r §4, 253r2 §2.6, §8, on a parsed unit: an unqualified `g()` at
/// file scope (holder `Out`, which no hold can tie) finds `legacy::det::g`
/// through `using namespace legacy;` and `legacy`'s `using namespace det;`. Its
/// route (Kiln's route set, the path of two directives) is walked: the first
/// directive holds (`Out`) and denotes `S` as written; the second, in a moving
/// opening, needs `M`: the walk dies at a directive, so the outcome is the
/// direct spelling `spell_m legacy::det` (FR1: `unseen`; the design's table
/// writes `spell_out x`, the shape of `g3`), counted as a hold gap
/// (`m4.rq.hold_gap_udir`). The same call inside a moving opening of `legacy`
/// (holder `M`, the directive's side) is walked: `keep`. The resident
/// `acme::zr` keeps U1 from retargeting `using namespace legacy;` (WP-266's
/// nested movers' view would: everything moves, and
/// `wp266_a_whole_move_nested_view_retargets_a_directive_with_a_nested_route` in
/// `relocate_render` verifies that image), so the walk reads it as written.
#[test]
fn rq_unqualified_udir_hold_gap_counted() {
    let files = [(
        "a.cpp",
        "namespace acme { inline int zr() { return 3; } }\nnamespace legacy { namespace det { inline int g() { return 1; } } using namespace det; }\nusing namespace legacy;\nint u() { return g(); }\nnamespace legacy { inline int k() { return g(); } }\n",
    )];
    let s = one("rq-hold-gap", &files, None, "");
    let d = dump(&s);
    let out = s.row(4, "g");
    assert!(out.facts.ends_with("udir=legacy::det"), "{d}");
    assert_eq!(
        (out.proposal_text.as_str(), out.class, out.unseen),
        ("spell_m legacy::det", RowClass::N, None),
        "{d}"
    );
    let inside = s.row(5, "g");
    assert!(inside.facts.ends_with("udir=legacy::det"), "{d}");
    assert_eq!(inside.proposal_text, "keep", "{d}");
    assert_eq!(s.counters["m4.rq.hold_gap_udir"], 1, "{d}");
}

// ---------------------------------------------------------------------------
// Fix round 2 (design 253r2), phase A: `denotes`, exposure and contest kinds on
// parsed units. The reader of §2.3 (route steps, first paths) is phase B's.

/// Design 253r2 §3, §8 (re-check probe `zz-a1`, proof `a1_pre`; mutant M3):
/// `M2 = legacy::L` at file scope, `L = a` an alias in a moving opening, `a`
/// opened twice (`ga` stays, `gm` moves). `M2`'s target walk is dead as written
/// (`L` needs `M` after the root's name sets `S`), so `M2::ga` and `M2::gm` are
/// `unseen` (`alias_dead`), never `keep` (clang 19 rejects `M2 = acme::L` with
/// `M2::ga()`). The target `legacy::L` itself is `reroot` (Kiln K-g, WP-4163:
/// `L`'s own target `a` has a route set; `unseen` before, an exposed step).
#[test]
fn rq_alias_of_moving_alias_not_keep() {
    let files = [(
        "a.cpp",
        "namespace legacy { namespace a { inline int ga() { return 0; } } }\nnamespace legacy { namespace a { inline int gm() { return 1; } } namespace L = a; }\nnamespace M2 = legacy::L;\nint u() { return M2::ga() + M2::gm(); }\n",
    )];
    let s = one("rq-a1", &files, None, "stay legacy::a::ga\n");
    let d = dump(&s);
    for text in ["M2::ga", "M2::gm"] {
        let r = s.row(4, text);
        assert_eq!(
            (r.proposal_text.as_str(), r.unseen, r.class),
            ("unseen", Some("alias_dead"), RowClass::N),
            "{text}: {d}"
        );
    }
    let l = s.row(3, "legacy::L");
    assert_eq!(l.proposal_text, "reroot", "{d}");
    assert_eq!(s.counters["m4.rq.unseen.alias_dead"], 2, "{d}");
}

/// Design 253r2 §3, §8 (re-check probe `zz-a1b`, proof `a1b_*`; mutant M3):
/// `L2 = ::legacy::L` inside the moving opening, `L` an alias in that opening.
/// `L2`'s target walk is dead as written (after `::legacy` the view is `S`; `L`
/// needs `M`), so `legacy::L2::ga` is `unseen` (`alias_dead`), not `reroot`
/// (clang 19 rejects `acme::L2::ga()` as written).
#[test]
fn rq_rooted_alias_through_moving_alias_not_reroot() {
    let files = [(
        "a.cpp",
        "namespace legacy { namespace a { inline int ga() { return 0; } } }\nnamespace legacy { namespace a { inline int gm() { return 1; } } namespace L = a; namespace L2 = ::legacy::L; }\nint u() { return legacy::L2::ga(); }\n",
    )];
    let s = one("rq-a1b", &files, None, "stay legacy::a::ga\n");
    let d = dump(&s);
    let r = s.row(3, "legacy::L2::ga");
    assert_eq!((r.proposal_text.as_str(), r.unseen), ("unseen", Some("alias_dead")), "{d}");
}

/// Design 253r2 §4, §8 (re-check probe `zz_r1_ck`, proof `ck/`; mutant M13): a
/// shared header's unqualified `f(1)` through directives to `legacy::a` and
/// `legacy::b`; unit 1 declares only `legacy::a::f`, unit 2 only
/// `legacy::b::f`. The proposals `spell_m legacy::a` and `spell_m legacy::b`
/// contest the site, and `contested` is the sum of the six kinds.
///
/// - `ck` as the re-check wrote it, the directives at file scope: phase B walks
///   them, and their `need(Out)` is a demanded side (253r §3, `Out` counts), so
///   the walks demand `{Out, M}`: `contested_split`. (The design's table gives
///   `contested_view`; it read FR1's walk, which skipped a directive at `Out`.)
/// - `ck-view`: the directives in a moving opening of `legacy`, `u` in another
///   opening the policy keeps: each walk dies at its directive (`need(M)` from
///   `S`) and demands `{M}` only: `contested_view`, same side, different view
///   (SF-1).
#[test]
fn rq_contest_same_side_different_view_has_a_kind() {
    let six = [
        "m4.rq.contested_refused",
        "m4.rq.contested_h",
        "m4.rq.contested_unseen",
        "m4.rq.contested_side",
        "m4.rq.contested_split",
        "m4.rq.contested_view",
    ];
    let units = |u: &'static str, m1: &'static str, m2: &'static str| {
        [
            ("u.h", u),
            ("fa.h", "#pragma once\nnamespace legacy::a { inline int f(int) { return 1; } }\n"),
            ("fb.h", "#pragma once\nnamespace legacy::b { inline int f(long) { return 2; } }\n"),
            ("m1.cpp", m1),
            ("m2.cpp", m2),
        ]
    };
    let cases: [(&str, &str, &str, &str, &str, u32, &str); 2] = [
        (
            "rq-ck",
            "#pragma once\nnamespace legacy { namespace a {} namespace b {} }\nusing namespace legacy::a;\nusing namespace legacy::b;\ninline int u() { return f(1); }\n",
            "#include \"fa.h\"\n#include \"u.h\"\nint m1() { return u(); }\n",
            "#include \"fb.h\"\n#include \"u.h\"\nint m2() { return u(); }\n",
            "",
            5,
            "m4.rq.contested_split",
        ),
        (
            "rq-ck-view",
            "#pragma once\nnamespace legacy { namespace a {} namespace b {} using namespace a; using namespace b; }\nnamespace legacy { inline int u() { return f(1); } }\n",
            "#include \"fa.h\"\n#include \"u.h\"\nint m1() { return legacy::u(); }\n",
            "#include \"fb.h\"\n#include \"u.h\"\nint m2() { return legacy::u(); }\n",
            "stay legacy::u\n",
            3,
            "m4.rq.contested_view",
        ),
    ];
    for (name, u, m1, m2, policy, line, kind) in cases {
        let files = units(u, m1, m2);
        let seen = many(name, &files, None, policy, &["m1.cpp", "m2.cpp"]);
        let d = dumps(&seen);
        assert_eq!(seen[0].row(line, "f").proposal_text, "spell_m legacy::a", "{name}: {d}");
        assert_eq!(seen[1].row(line, "f").proposal_text, "spell_m legacy::b", "{name}: {d}");
        let t = tally(&seen);
        let c: BTreeMap<String, u64> =
            t.counters().into_iter().map(|c| (c.name, c.value)).collect();
        assert_eq!((c["m4.rq.contested"], c[kind]), (1, 1), "{name}: {c:?}\n{d}");
        assert_eq!(c["m4.rq.contested"], six.iter().map(|k| c[*k]).sum::<u64>(), "{c:?}");
    }
}

/// Design 253r2 §2.4 (a), §8: `a::gm()` in a moving opening, `a` a namespace
/// under the root found by unqualified lookup, all moving. With Kiln K-g
/// (WP-4163, `3d7493648`) `a` has a route set listing every retained
/// declaration: read, it is one route that leaves `M`: `keep`. (Before K-g it
/// had only the first-path record, an exposed step: `unseen`, `step_multi`;
/// with K-g no parsed step reaches the first-path record, so mutant M7 is
/// pinned by `rq_walk_exposed_only_from_m` (hand-built) and by exposure (b),
/// `rq_step_qualified_two_paths_not_reroot`.)
#[test]
fn rq_step_exposed_from_moving_holder() {
    let files = [(
        "a.cpp",
        "namespace legacy { namespace a { inline int gm() { return 1; } } inline int h() { return a::gm(); } }\nint u() { return legacy::h(); }\n",
    )];
    let s = one("rq-step-m", &files, None, "");
    let d = dump(&s);
    let r = s.row(1, "a::gm");
    assert_eq!((r.proposal_text.as_str(), r.unseen), ("keep", None), "{d}");
    assert!(s.row(1, "a").facts.contains("routes=Complete"), "{d}");
    assert_eq!(s.counters["m4.rq.unseen.step_multi"], 0, "{d}");
}

/// Design 253r2 §2.4, lemma L1, §8 (mutant M8): the same step from a staying
/// holder is read (`Exposed` is nothing from `S`): `a::ka()` in a staying `h`,
/// `ka` staying, keeps.
#[test]
fn rq_step_from_staying_holder_keeps() {
    let files = [(
        "a.cpp",
        "namespace legacy { namespace a { inline int ka() { return 1; } } inline int h() { return a::ka(); } }\nint u() { return legacy::h(); }\n",
    )];
    let s = one("rq-step-s", &files, None, "stay legacy::a::ka\nstay legacy::h\n");
    let d = dump(&s);
    let r = s.row(1, "a::ka");
    assert_eq!((r.proposal_text.as_str(), r.unseen), ("keep", None), "{d}");
    assert_eq!(s.counters["m4.rq.unseen.step_multi"], 0, "{d}");
}

/// Design 253r2 §2.4 (a), §8 (proof `t2_pre`; mutant M7): `a` in `a::gm()`,
/// in a moving opening, is found both as the namespace `legacy::a` and as the
/// alias `legacy::P::a` through `using namespace P;`. Under the relocation the
/// two name different views; `keep` is wrong (clang 19). With Kiln K-g
/// (WP-4163) both are routes of one step (253r2 §2.2; RQ-14 counts a namespace
/// and its alias as one step): the namespace leaves `M`, the alias (rooted
/// target) `S`: they disagree. Design 253r3 §6 (RQ-26): a step whose alive
/// routes disagree is `unseen` (`step_disagree`), never the direct spelling
/// (FR2's `spell_m legacy::a` was right here, but the same spelling is
/// ill-formed at `h1`; mutants X1, X2 on a parsed unit).
#[test]
fn rq_step_two_declarations_not_keep() {
    let files = [(
        "a.cpp",
        "namespace legacy { namespace a { inline int ka() { return 7; } } }\nnamespace legacy {\nnamespace a { inline int gm() { return 1; } }\nnamespace P { namespace a = ::legacy::a; }\nusing namespace P;\ninline int h() { return a::gm(); }\n}\nint main() { return legacy::h(); }\n",
    )];
    let s = one("rq-t2", &files, None, "stay legacy::a::ka\n");
    let d = dump(&s);
    let a = s.row(6, "a");
    assert!(a.facts.contains("routes=Complete[\"legacy::a@"), "{d}");
    assert!(a.facts.contains("\"legacy::P::a@"), "{d}");
    assert_eq!(a.proposal, Proposal::Prefix, "{d}");
    let r = s.row(6, "a::gm");
    assert_eq!((r.proposal_text.as_str(), r.unseen), ("unseen", Some("step_disagree")), "{d}");
}

/// Design 253r2 §3, the bug class "a fact derived from a walk that is not alive
/// as written" (fix round 2 variant probes): `denotes` of an alias whose target
/// walk is dead is `unseen` (`alias_dead`) in every position. `L3 =
/// ::legacy::L` in a staying opening (an alias at `S` naming an alias at `M`);
/// a block-scope `D = legacy::L` at file scope; `L2 = L1` in a moving opening,
/// `L1 = ::legacy::a` (nothing in `a` stays, so `L1` is respelled and denotes `M`:
/// `reroot`). Controls: `L = ::legacy::a` in a moving opening, the same; and `R =
/// ::legacy::a` through which a stayer is found too, which denotes `S` as written,
/// so the moving `gm` is spelled directly (`spell_m legacy::a`), not rerooted.
#[test]
fn rq_denotes_dead_target_positions() {
    let base = "namespace legacy { namespace a { inline int ga() { return 0; } } }\nnamespace legacy { namespace a { inline int gm() { return 1; } } namespace L = a; }\n";
    let s_names_m = format!(
        "{base}namespace legacy {{ namespace L3 = ::legacy::L; inline int s() {{ return 0; }} }}\nint u() {{ return legacy::L3::ga(); }}\n"
    );
    let block = format!("{base}int u() {{ namespace D = legacy::L; return D::ga(); }}\n");
    let chain = "namespace legacy { namespace a { inline int gm() { return 1; } } namespace L1 = ::legacy::a; namespace L2 = L1; }\nint u() { return legacy::L2::gm(); }\n";
    let rooted = "namespace legacy { namespace a { inline int gm() { return 1; } } namespace L = ::legacy::a; }\nint u() { return legacy::L::gm(); }\n";
    let mixed = format!(
        "{base}namespace legacy {{ namespace R = ::legacy::a; }}\nint u() {{ return legacy::R::ga() + legacy::R::gm(); }}\n"
    );
    let cases: [(&str, &str, &str, u32, &str, &str); 5] = [
        (
            "rq-dead-s-names-m",
            &s_names_m,
            "stay legacy::a::ga\nstay legacy::s\n",
            4,
            "legacy::L3::ga",
            "unseen",
        ),
        ("rq-dead-block", &block, "stay legacy::a::ga\n", 3, "D::ga", "unseen"),
        ("rq-dead-chain", chain, "", 2, "legacy::L2::gm", "reroot"),
        ("rq-dead-rooted-control", rooted, "", 2, "legacy::L::gm", "reroot"),
        (
            "rq-dead-rooted-mixed",
            &mixed,
            "stay legacy::a::ga\n",
            4,
            "legacy::R::gm",
            "spell_m legacy::a",
        ),
    ];
    for (name, text, policy, line, row, want) in cases {
        let s = one(name, &[("a.cpp", text)], None, policy);
        let d = dump(&s);
        let r = s.row(line, row);
        let cause = (want == "unseen").then_some("alias_dead");
        assert_eq!((r.proposal_text.as_str(), r.unseen), (want, cause), "{name}: {d}");
    }
}

/// Design 253r2 §3 (mutant M3, "`denotes` returns `S` for a dead target through
/// the root"): the shapes of `a1` and `a1b` with the inner alias rooted, `L =
/// ::legacy::a` in a moving opening, so that `L`'s own `denotes` is alive (`S`)
/// and the outer target walk is dead, not unseen: after the root's name the
/// view is `S` and `L` needs `M`. `M2 = legacy::L` at file scope and `L2 =
/// ::legacy::L` inside the moving opening are `unseen` (`alias_dead`) wherever
/// they are used: P0 does not assume the edit it proposes for `legacy::L`.
#[test]
fn rq_denotes_dead_target_through_root_is_unseen() {
    let base = "namespace legacy { namespace a { inline int ga() { return 0; } } }\nnamespace legacy { namespace a { inline int gm() { return 1; } } namespace L = ::legacy::a; namespace L2 = ::legacy::L; }\n";
    let text = format!(
        "{base}namespace M2 = legacy::L;\nint u() {{ return M2::ga() + M2::gm() + legacy::L2::ga(); }}\n"
    );
    let s = one("rq-dead-through-root", &[("a.cpp", &text)], None, "stay legacy::a::ga\n");
    let d = dump(&s);
    for row in ["M2::ga", "M2::gm", "legacy::L2::ga"] {
        let r = s.row(4, row);
        assert_eq!(
            (r.proposal_text.as_str(), r.unseen),
            ("unseen", Some("alias_dead")),
            "{row}: {d}"
        );
    }
    // The target `legacy::L` itself is walked: `reroot` (its `need(M)` holds on
    // `W(M)`, and `L` denotes `S` as written).
    assert_eq!(s.row(3, "legacy::L").proposal_text, "reroot", "{d}");
}

// ---------------------------------------------------------------------------
// Fix round 2 (design 253r2), phase B: the reader of §2.3 on parsed units.

/// Design 253r2 §2.2, §8 (re-check probes `zz-g3`, `zz-g4`, proofs `g3_*`,
/// `g4_*`; mutant M1): a variable `v` and a type `T` found through `legacy`'s
/// `using namespace A2;` and then `A2`'s `using namespace x;` (outside the
/// root). Kiln's first-path record holds both directives; reading only the last
/// (FR1's `using_directive`) saw `Out` and kept. `g3`: the first directive is a
/// read-only dependency's (`S`), the holder moves; `g4`: the mirror, the
/// directive's opening moves and the holder stays. Each walk dies at its first
/// directive: the direct spelling `spell_out x` (clang 19: `keep` is
/// ill-formed), counted as a hold gap.
#[test]
fn rq_unqualified_udir_outer_link_other_side_not_keep() {
    let dep = "#pragma once\nnamespace x { inline int v = 1; struct T { int k = 1; }; }\nnamespace A2 { using namespace x; }\nnamespace legacy { using namespace A2; }\n";
    let a = "#include \"dep/d.h\"\nnamespace legacy { inline int g() { return v; } inline int h() { T t; return t.k; } }\nint main() { return legacy::g() + legacy::h(); }\n";
    let s = one("rq-g3", &[("dep/d.h", dep), ("a.cpp", a)], Some("dep"), "");
    let d = dump(&s);
    for text in ["v", "T"] {
        let r = s.row(2, text);
        assert_eq!((r.proposal_text.as_str(), r.unseen), ("spell_out x", None), "g3 {text}: {d}");
    }
    assert_eq!(s.counters["m4.rq.hold_gap_udir"], 2, "{d}");
    let a2 = "namespace x { inline int v = 1; struct T { int k = 1; }; }\nnamespace A2 { using namespace x; }\nnamespace legacy { using namespace A2; inline int mv() { return 0; } }\nnamespace legacy { inline int g() { return v; } inline int h() { T t; return t.k; } }\nint main() { return legacy::g() + legacy::h() + legacy::mv(); }\n";
    let s = one("rq-g4", &[("a.cpp", a2)], None, "stay legacy::g\nstay legacy::h\n");
    let d = dump(&s);
    for text in ["v", "T"] {
        let r = s.row(4, text);
        assert_eq!((r.proposal_text.as_str(), r.unseen), ("spell_out x", None), "g4 {text}: {d}");
    }
    assert_eq!(s.counters["m4.rq.hold_gap_udir"], 2, "{d}");
}

/// Design 253r2 §8 (re-check probes `zz-g1`, `zz-g2`, clang `g1_*`, `g2_*`):
/// the call twins of `g3`/`g4`, where `keep` from a moved holder would bind
/// `::f(long)` silently. Until WP-245 extraction refused a call row reached
/// through a path of two directives; WP-245 Scope 3 retires that 2-hop
/// fail-closed refusal: kind 7's `ord_udir` holds every directive of the path
/// (`spec/migrate.md` §2.2, kind 7). The hold keeps the caller with the first
/// directive, as one directive does in `rq_route_unqualified_udir_held_caller_keeps`
/// (p8): `g1`, the first directive a read-only dependency's, keeps
/// `legacy::g()` on S; `g2`, all owned, keeps `legacy::g()` and `legacy::mv()`
/// on S (the owned `using namespace A2;` in `legacy` is content-keyed and pins
/// its root, as its single-link twin is refused `unkeyed_unit`; not the `Fixed`
/// outer link: review 245 N-5, WP-305 notes), and the
/// plan refuses the opening (`UnkeyedUnit`, pinned by `legacy::mv()`). No
/// claim replaces anything, so `keep` is right and the image is the pre-image:
/// clang 19 pre and post exit 1 (`x::f(int)`) in both. `slip verify` with the
/// rule plus `kept legacy::g()`: `g1` verified; `g2` (plus `kept legacy::mv()`)
/// verifies its observer with no finding, and agreement lists the directive
/// `legacy::(unnamed)` as stale, as a refused unit is.
#[test]
fn rq_unqualified_udir_outer_link_calls_held_keep() {
    let dep = "#pragma once\nnamespace x { inline int f(int) { return 1; } }\nnamespace A2 { using namespace x; }\ninline int f(long) { return 2; }\nnamespace legacy { using namespace A2; }\n";
    let a = "#include \"dep/d.h\"\nnamespace legacy { inline int g() { return f(1); } }\nint main() { return legacy::g(); }\n";
    let a2 = "namespace x { inline int f(int) { return 1; } }\nnamespace A2 { using namespace x; }\ninline int f(long) { return 2; }\nnamespace legacy { using namespace A2; inline int mv() { return 0; } }\nnamespace legacy { inline int g() { return f(1); } }\nint main() { return legacy::g() + legacy::mv(); }\n";
    let s = one("rq-g1", &[("dep/d.h", dep), ("a.cpp", a)], Some("dep"), "");
    let d = dump(&s);
    assert_eq!(s.side("legacy::g()", 2), Side::S, "{d}");
    let f = s.row(2, "f");
    assert_eq!((f.proposal_text.as_str(), f.unseen), ("keep", None), "g1: {d}");
    assert!(s.claims().iter().all(|c| c.stance != Stance::Replace), "g1: {:#?}", s.claims());
    let s = one("rq-g2", &[("a.cpp", a2)], None, "");
    let d = dump(&s);
    assert_eq!(s.side("legacy::g()", 5), Side::S, "{d}");
    assert_eq!(s.side("legacy::mv()", 4), Side::S, "{d}");
    let f = s.row(5, "f");
    assert_eq!((f.proposal_text.as_str(), f.unseen), ("keep", None), "g2: {d}");
    assert!(s.claims().iter().all(|c| c.stance != Stance::Replace), "g2: {:#?}", s.claims());
    assert!(
        s.claims().iter().any(|c| c.text == "namespace" && c.stance == Stance::Refuse),
        "g2: {:#?}",
        s.claims()
    );
}

/// Review 245 MF-1, end-to-end pin `t10_block_chain_capture` of the fold's
/// every-link liveness check (kind 7 `ord_udir`, `route_is_alive`), folded
/// `Unwired` as production folds. `f` calls `h(1)`, found as `ext::h(int)`
/// through a path of two directives: the block-scope `using namespace ::hub;`
/// in the moving `f` and `hub`'s `using namespace ::ext;` above the root. The
/// read-only `acme` declares `h(long)`, which would capture the call once `f`
/// sits in `acme`. The hold keeps `f`, the root is `Mixed` and refuses
/// `stay_not_honoured`, so nothing is edited. With `all` -> `any` in
/// `route_is_alive` (mutant R2) the run edited the root and the program changed
/// (exit 15 -> 39); only `slip verify` stopped it.
#[test]
fn rq_udir_block_chain_capture_refused_stay_not_honoured() {
    let dep = "#pragma once\nnamespace acme { constexpr int h(long) { return 3; } struct E { int e = 9; }; }\n";
    let a = "#include \"dep/acme.h\"\nnamespace ext { constexpr int h(int) { return 1; } struct E { int e = 5; }; }\nnamespace hub { using namespace ::ext; }\nnamespace legacy {\ninline int f() { using namespace ::hub; return h(1); }\ninline int t() { using namespace ::hub; E x; return x.e; }\n}\nint main() { return legacy::f() * 10 + legacy::t(); }\n";
    let s = run(&Case {
        name: "rq-t10",
        files: &[("dep/acme.h", dep), ("a.cpp", a)],
        readonly: Some("dep"),
        policy: "",
        mains: &["a.cpp"],
        patch_a: None,
        from: "legacy",
        plants: &[],
        wraps: Wraps::Unwired,
        whole: false,
        decline: &[],
    })
    .pop()
    .unwrap();
    let d = dump(&s);
    assert_eq!(s.fold_refusals, [("a.cpp".to_owned(), BlockRefusalKind::StayNotHonoured)], "{d}");
    assert!(s.refused, "{d}");
    assert_eq!(s.refused_roots.len(), 1, "{d}");
    assert!(s.refused_roots[0].path.ends_with(b"/a.cpp"), "{d}");
}

/// Design 253r2 §2.2, §8 (proof `un_*`; mutant M2): `v` in `x`'s unnamed
/// namespace, found through a read-only `using namespace x;` in `legacy`, from
/// a moving holder. The path holds the dependency's directive and then the
/// implicit directive of the unnamed namespace; the first is on the other side:
/// `spell_out x`, not `keep` (clang 19: `keep` is ill-formed).
#[test]
fn rq_unqualified_udir_unnamed_inner_link_not_keep() {
    let dep = "#pragma once\nnamespace x { namespace { int v = 1; } }\nnamespace legacy { using namespace x; }\n";
    let a = "#include \"dep/d.h\"\nnamespace legacy { inline int g() { return v; } }\nint main() { return legacy::g(); }\n";
    let s = one("rq-un", &[("dep/d.h", dep), ("a.cpp", a)], Some("dep"), "");
    let d = dump(&s);
    let r = s.row(2, "v");
    assert_eq!((r.proposal_text.as_str(), r.unseen), ("spell_out x", None), "{d}");
}

/// Design 253r2 §2.2 C4, §8 (proofs `sh_*`, `sv_*`; mutant M5): a moving `q`
/// holds `using namespace ::legacy::det;`, `det` a read-only dependency's.
/// Unqualified lookup from `q::g` (moving) meets the directive's names at
/// `legacy`, the nearest enclosing namespace of both; once `q` moves that
/// scope is `acme`, where `f(int)` (moving with it) now hides nothing and is
/// hidden by nothing: the call rebinds silently (clang 19: exit 1, not 2). The
/// walk's `Shift` kills it: `spell_s legacy::det` for the call; `spell_s
/// legacy::q::det` for the variable (`sv`).
#[test]
fn rq_udir_scope_shift_call_not_keep() {
    let dep =
        "#pragma once\nnamespace legacy { namespace det { inline int f(long) { return 2; } } }\n";
    let a = "#include \"dep/d.h\"\nnamespace legacy {\ninline int f(int) { return 1; }\nnamespace q { using namespace ::legacy::det; inline int g() { return f(1L); } }\n}\nint main() { return legacy::q::g(); }\n";
    let s = one("rq-sh", &[("dep/d.h", dep), ("a.cpp", a)], Some("dep"), "");
    let d = dump(&s);
    let r = s.row(4, "f");
    assert_eq!((r.proposal_text.as_str(), r.unseen), ("spell_s legacy::det", None), "{d}");
}

/// See `rq_udir_scope_shift_call_not_keep`: the variable twin (`sv`).
#[test]
fn rq_udir_scope_shift_variable_not_keep() {
    let dep =
        "#pragma once\nnamespace legacy { namespace q { namespace det { inline int v = 2; } } }\n";
    let a = "#include \"dep/d.h\"\nnamespace legacy {\ninline int v = 1;\nnamespace q { namespace r { using namespace ::legacy::q::det; inline int g() { return v; } } }\n}\nint main() { return legacy::q::r::g(); }\n";
    let s = one("rq-sv", &[("dep/d.h", dep), ("a.cpp", a)], Some("dep"), "");
    let d = dump(&s);
    let r = s.row(4, "v");
    assert_eq!((r.proposal_text.as_str(), r.unseen), ("spell_s legacy::q::det", None), "{d}");
}

/// Design 253r2 §2.2 C4, §8 (mutant M6): the shift is for unqualified lookup
/// only. `legacy::q::f(1L)` over `sh`'s declarations is a qualified lookup in
/// `q`: the directive is a member of `q`'s view, nothing shifts, and the walk
/// is alive with the root respelled: `reroot`.
#[test]
fn rq_udir_cross_side_qualified_is_walked() {
    let dep =
        "#pragma once\nnamespace legacy { namespace det { inline int f(long) { return 2; } } }\n";
    let a = "#include \"dep/d.h\"\nnamespace legacy {\ninline int f(int) { return 1; }\nnamespace q { using namespace ::legacy::det; inline int g() { return 0; } }\n}\nint main() { return legacy::q::f(1L) + legacy::q::g(); }\n";
    let s = one("rq-shq", &[("dep/d.h", dep), ("a.cpp", a)], Some("dep"), "");
    let d = dump(&s);
    let r = s.row(6, "legacy::q::f");
    assert_eq!((r.proposal_text.as_str(), r.unseen), ("reroot", None), "{d}");
}

/// Design 253r2 §2.3 exposure (b), §8 (proof `qp_*`; mutant M9): in
/// `legacy::q::a::gm()` the step `a` is found by qualified lookup in `q`
/// through two directives (`using namespace b;`, `using namespace
/// ::legacy::b;`), to the one namespace `legacy::b::a` opened on both sides.
/// Kiln's qualified route set holds one path per declaration, not every path:
/// a step reached through a written directive is `unseen` (`step_paths`), now
/// and with K-g (clang 19: `reroot` is ambiguous).
#[test]
fn rq_step_qualified_two_paths_not_reroot() {
    let files = [(
        "a.cpp",
        "namespace legacy { namespace b { namespace a { inline int ka() { return 7; } } } }\nnamespace legacy {\nnamespace b { namespace a { inline int gm() { return 1; } } }\nnamespace q { using namespace b; using namespace ::legacy::b; }\n}\nint main() { return legacy::q::a::gm(); }\n",
    )];
    let s = one("rq-qp", &files, None, "stay legacy::b::a::ka\n");
    let d = dump(&s);
    let r = s.row(6, "legacy::q::a::gm");
    assert_eq!((r.proposal_text.as_str(), r.unseen), ("unseen", Some("step_paths")), "{d}");
}

/// Design 253r2 §2.4, §8 (lemma L1): a step found through a file-scope
/// `using namespace legacy;` from a file-scope holder (`Out`). The directive
/// holds and enters `legacy` as written (`S`); `a` is read through it, and `gm`
/// (moving) is spelled directly. WP-343 (`spec/landed/migrate/WP-343.md`): the
/// directive is paired (`legacy::a` keeps a part on each side), so `a` through
/// both directives would be ambiguous and `ka` (staying) is spelled too.
#[test]
fn rq_step_from_file_scope_directive() {
    let files = [(
        "a.cpp",
        "namespace legacy { namespace a { inline int ka() { return 7; } } }\nnamespace legacy { namespace a { inline int gm() { return 1; } } }\nusing namespace legacy;\nint u() { return a::ka() + a::gm(); }\n",
    )];
    let s = one("rq-step-fs", &files, None, "stay legacy::a::ka\n");
    let d = dump(&s);
    let ka = s.row(4, "a::ka");
    assert_eq!((ka.proposal_text.as_str(), ka.unseen), ("spell_s legacy::a", None), "{d}");
    let gm = s.row(4, "a::gm");
    assert_eq!((gm.proposal_text.as_str(), gm.unseen), ("spell_m legacy::a", None), "{d}");
}

/// Design 253r2 §2.3, §8 (mutant M11): `f(1)` in the staying `legacy::q::h`
/// finds `x::f` through two one-hop directives, `q`'s own and `legacy`'s (in
/// an opening that would move): two `Ordinary` routes to one declaration, both
/// selected (`sel=**`), and both read. §8's shape (two `using namespace x;` in
/// `legacy`, one staying, one moving) has no fold basis: two directives to one
/// target in one namespace on two sides are one content key, which the fold
/// refuses (`ContentKeySplit`); through `using namespace legacy;` at file scope
/// the call is two hops, which extraction refuses (kind 7); and here the
/// fold's S4 hold keeps every directive on the call's routes with its staying
/// holder, so `legacy::mv` stays and the walk keeps, rightly. The walk's rule
/// that every route of an anchor must hold is pinned on hand-built routes
/// (`rq_walk_anchor_every_route_must_hold`, `rows.rs`); the reader's half
/// (M11) has no parsed killer while those three rules stand.
#[test]
fn rq_walk_every_selected_route_is_read() {
    let x = "namespace x { inline int f(int) { return 1; } }\n";
    let mv = "namespace legacy { using namespace x; inline int mv() { return 0; } }\n";
    let st =
        "namespace legacy { namespace q { using namespace x; inline int h() { return f(1); } } }\n";
    let tail = "int main() { return legacy::q::h() + legacy::mv(); }\n";
    let src = format!("{x}{mv}{st}{tail}");
    let s = one("rq-every-route", &[("a.cpp", src.as_str())], None, "stay legacy::q::h\n");
    let d = dump(&s);
    assert_eq!(s.side("legacy::mv()", 2), Side::S, "{d}");
    let r = s.row(3, "f");
    assert!(
        r.facts.contains("routes=Complete[\"x::f(int)@a.cpp:1\", \"x::f(int)@a.cpp:1\"] sel=**"),
        "{d}"
    );
    assert_eq!((r.proposal_text.as_str(), r.unseen), ("keep", None), "{d}");
    // `legacy`'s directive after `h` is not on the route (C++ looks up at the
    // point of use): one route, and `legacy::mv` moves.
    let src = format!("{x}{st}{mv}{tail}");
    let s = one("rq-every-route-sf", &[("a.cpp", src.as_str())], None, "stay legacy::q::h\n");
    let d = dump(&s);
    assert_eq!(s.side("legacy::mv()", 3), Side::M, "{d}");
    let r = s.row(2, "f");
    assert!(r.facts.contains("routes=Complete[\"x::f(int)@a.cpp:1\"] sel=*"), "{d}");
    assert_eq!((r.proposal_text.as_str(), r.unseen), ("keep", None), "{d}");
}

/// Design 253r2 §2.2 route agreement, §8 (proof `ag_*`): `Q::L` is found
/// through `Q`'s two directives as `P1::L = legacy::a` (file scope: enters `S`
/// as written) and `P2::L = a` (moving opening: enters `M`). Neither `Q::L::gm`
/// nor `Q::L::ka` may keep (clang 19: `keep` is ambiguous). §8 expects, with
/// K-g, the disagreement (`spell_m legacy::a`, `spell_s legacy::a`); but `L`
/// is a qualified lookup in `Q` through written directives, exposure (b) of
/// §2.3/§2.4, which K-g does not touch: from the moving `h` the step is
/// `unseen` (`step_paths`). Design 253r3 §9 lists this test as flipping to
/// `step_disagree`; by its own §6 table rule 1 (an unseen route) matches before
/// rule 2 (disagreement), so the exposure's `step_paths` stands, as FR2 found.
/// (The parsed disagreement, mutants X1 and X2, is
/// `rq_step_two_declarations_not_keep`.)
#[test]
fn rq_walk_route_agreement_two_aliases() {
    let files = [(
        "a.cpp",
        "namespace legacy { namespace a { inline int ka() { return 7; } } }\nnamespace P1 { namespace L = legacy::a; }\nnamespace legacy {\nnamespace a { inline int gm() { return 1; } }\nnamespace P2 { namespace L = a; }\nnamespace Q { using namespace P1; using namespace P2; }\ninline int h() { return Q::L::gm() + Q::L::ka(); }\n}\nint main() { return legacy::h(); }\n",
    )];
    let s = one("rq-ag", &files, None, "stay legacy::a::ka\n");
    let d = dump(&s);
    for text in ["Q::L::gm", "Q::L::ka"] {
        let r = s.row(7, text);
        assert_eq!(
            (r.proposal_text.as_str(), r.unseen),
            ("unseen", Some("step_paths")),
            "{text}: {d}"
        );
    }
}

// Carried from design 253r §6 "253b" (now fix round 2, 253r2 §8), names
// unchanged: the route walk on Kiln's route sets (WP-4142).

/// F1 shape 1 (review-253 `udir_*`): `legacy::f(1)` finds `x::f(int)` through
/// a directive in a moving opening; the read-only directive to `y::f(long)`
/// stays. The directive step's `need(M)` holds on `W(M)`: `reroot` (mutant
/// M14 / W1: without the step's `need` the staying `W(S)` would hold too, and
/// `keep` rebinds the call).
const F1_SHAPE1: [(&str, &str); 3] = [
    (
        "dep/d.h",
        "#pragma once\nnamespace y { inline int f(long) { return 2; } }\nnamespace legacy { using namespace y; }\n",
    ),
    (
        "own.h",
        "#pragma once\nnamespace x { inline int f(int) { return 1; } }\nnamespace legacy { using namespace x; inline int keepme() { return 0; } }\n",
    ),
    ("a.cpp", "#include \"dep/d.h\"\n#include \"own.h\"\nint u() { return legacy::f(1); }\n"),
];

#[test]
fn rq_route_udir_first_hop_moves_reroot() {
    let s = one("rq-route-f1", &F1_SHAPE1, Some("dep"), "");
    let d = dump(&s);
    let f = s.row(3, "legacy::f");
    assert_eq!((f.proposal_text.as_str(), f.unseen), ("reroot", None), "{d}");
}

/// F1 shape 2 (review-253 `udir2_*`; W2): the prefix component `legacy::a` of
/// `legacy::a::f()` finds `x::a` through a moving directive; every component is
/// walked, not only the anchor: `reroot` (`keep` dangles).
#[test]
fn rq_route_udir_prefix_component_reroot() {
    let files = [(
        "a.cpp",
        "namespace x { namespace a { inline int f() { return 1; } } }\nnamespace legacy { using namespace x; inline int k() { return 0; } }\nint u() { return legacy::a::f(); }\n",
    )];
    let s = one("rq-route-f1b", &files, None, "");
    let d = dump(&s);
    assert_eq!(s.row(3, "legacy::a").proposal, Proposal::Prefix, "{d}");
    let f = s.row(3, "legacy::a::f");
    assert_eq!((f.proposal_text.as_str(), f.unseen), ("reroot", None), "{d}");
}

/// F1 shape 1's loser (W3): the `Qualified` set holds a route for each found
/// declaration, `x::f(int)` through the moving directive and `y::f(long)`
/// through the staying one; only the selected route of an anchor is read
/// (Kiln K-a, `route_selected`), so the walk is `reroot`, not dead (which
/// would spell `x::f` directly).
#[test]
fn rq_route_selected_only() {
    let s = one("rq-route-sel", &F1_SHAPE1, Some("dep"), "");
    let d = dump(&s);
    let f = s.row(3, "legacy::f");
    assert!(f.facts.contains("x::f(int)@own.h:2"), "{d}");
    assert!(f.facts.contains("y::f(long)@d.h:2"), "{d}");
    assert_eq!((f.proposal_text.as_str(), f.unseen), ("reroot", None), "{d}");
}

/// Design 253r proof `p2`: a path of two directives, the first in a moving
/// opening (`legacy` → `x` → `z`), a read-only directive to `w::f(long)`
/// beside it: `reroot` (clang 19: `keep` binds `f(long)`).
#[test]
fn rq_route_udir_path_of_two_reroot() {
    let files = [
        (
            "dep/d.h",
            "#pragma once\nnamespace w { inline int f(long) { return 2; } }\nnamespace legacy { using namespace w; }\n",
        ),
        (
            "a.cpp",
            "#include \"dep/d.h\"\nnamespace z { inline int f(int) { return 1; } }\nnamespace x { using namespace z; }\nnamespace legacy { using namespace x; inline int k() { return 0; } }\nint u() { return legacy::f(1); }\n",
        ),
    ];
    let s = one("rq-route-p2", &files, Some("dep"), "");
    let d = dump(&s);
    let f = s.row(5, "legacy::f");
    assert_eq!((f.proposal_text.as_str(), f.unseen), ("reroot", None), "{d}");
}

/// Design 253r proof `p4` (W4, W12): a read-only `using namespace det;` in
/// `legacy` nominates `det`, whose owned `f(int)` moves while the dependency's
/// `f(long)` stays. The directive holds on `W(S)` only and enters `det` at `S`,
/// where `f(int)` is not: dead, so the direct spelling of the found
/// declaration's namespace, `spell_m legacy::det` (clang 19: `acme::f` is
/// ill-formed, `keep` binds `f(long)`).
#[test]
fn rq_route_udir_readonly_nominates_owned_direct() {
    let files = [
        (
            "dep/d.h",
            "#pragma once\nnamespace legacy { namespace det { inline int f(long) { return 2; } } using namespace det; }\n",
        ),
        (
            "a.cpp",
            "#include \"dep/d.h\"\nnamespace legacy { namespace det { inline int f(int) { return 1; } } inline int k() { return 0; } }\nint u() { return legacy::f(1); }\n",
        ),
    ];
    let s = one("rq-route-p4", &files, Some("dep"), "");
    let d = dump(&s);
    let f = s.row(3, "legacy::f");
    assert_eq!((f.proposal_text.as_str(), f.unseen), ("spell_m legacy::det", None), "{d}");
}

/// Design 253r proof `p5` (W11, mutant M14): the first hop is a read-only
/// directive (`S`) to `x`, outside the root; other members of `legacy` move.
/// `W(S)` holds (the step's `need(S)`, then `need(Out)`): `keep` (clang 19:
/// `acme::f` is ill-formed).
#[test]
fn rq_route_udir_first_hop_stays_keep() {
    let files = [
        (
            "dep/d.h",
            "#pragma once\nnamespace x { inline int f(int) { return 1; } }\nnamespace legacy { using namespace x; }\n",
        ),
        (
            "a.cpp",
            "#include \"dep/d.h\"\nnamespace legacy { inline int k() { return 0; } }\nint u() { return legacy::f(1) + legacy::k(); }\n",
        ),
    ];
    let s = one("rq-route-p5", &files, Some("dep"), "");
    let d = dump(&s);
    let f = s.row(3, "legacy::f");
    assert_eq!((f.proposal_text.as_str(), f.unseen), ("keep", None), "{d}");
}

/// Design 253r proof `p12`: the prefix `legacy::a` is reached through a
/// read-only `using namespace det;`; the anchor `f` moves. `W(S)` dies at the
/// anchor (`need(M)` after the staying directive entered `S`), so `keep` is
/// out (clang 19: ill-formed). 253r expected the direct spelling `spell_m
/// legacy::det::a`; under 253r2 the step `a` is a qualified lookup through a
/// written directive, exposure (b), and `W(M)` reaches it at `M`: `unseen`
/// (`step_paths`, row 1 of the outcome table), until Kiln K-h.
#[test]
fn rq_route_prefix_through_staying_directive_direct() {
    let files = [
        (
            "dep/d.h",
            "#pragma once\nnamespace legacy { namespace det { namespace a { } } using namespace det; }\n",
        ),
        (
            "a.cpp",
            "#include \"dep/d.h\"\nnamespace legacy { namespace det { namespace a { inline int f() { return 1; } } } }\nint u() { return legacy::a::f(); }\n",
        ),
    ];
    let s = one("rq-route-p12", &files, Some("dep"), "");
    let d = dump(&s);
    let f = s.row(3, "legacy::a::f");
    assert_eq!((f.proposal_text.as_str(), f.unseen), ("unseen", Some("step_paths")), "{d}");
}

/// Design 253r §2.1 (F4 with the route populated): an `Inline` step is
/// transparent: `legacy::f()` with `f` in the moving inline `legacy::v1` is
/// `reroot`.
#[test]
fn rq_route_inline_step_transparent() {
    let files = [(
        "a.cpp",
        "namespace legacy { inline namespace v1 { inline int f() { return 1; } } }\nint u() { return legacy::f(); }\n",
    )];
    let s = one("rq-route-inl", &files, None, "");
    let d = dump(&s);
    let f = s.row(2, "legacy::f");
    assert_eq!((f.proposal_text.as_str(), f.unseen), ("reroot", None), "{d}");
}

/// Design 253r §2.1 (W10): the implicit directive of an unnamed namespace is
/// transparent, not a sided hop: `legacy::f()` with `f` in a moving
/// `legacy::{unnamed}` is `reroot`.
#[test]
fn rq_route_unnamed_namespace_step_transparent() {
    let files = [(
        "a.cpp",
        "namespace legacy { namespace { inline int f() { return 1; } } }\nint u() { return legacy::f(); }\n",
    )];
    let s = one("rq-route-unn", &files, None, "");
    let d = dump(&s);
    let f = s.row(2, "legacy::f");
    assert_eq!((f.proposal_text.as_str(), f.unseen), ("reroot", None), "{d}");
}

/// Design 253r §5 K-b's repro, `f` moving: `::f()` found through a file-scope
/// `using namespace legacy;` is a `Qualified` route in the translation unit
/// with one directive step. The directive holds (`Out`) and enters `legacy`
/// as written (`S`); `f` needs `M`: `spell_m legacy`. Since WP-305 (U1) that is
/// the directive written in a macro body (kept, per-use fallback); written
/// plainly, everything it reaches moves, so U1 retargets it and P0 walks the
/// after-image directive into `M`: `keep`.
#[test]
fn rq_route_global_qualifier_through_directive() {
    for (name, text, line, want) in [
        (
            "rq-route-glob",
            "namespace legacy { inline int f() { return 1; } }\nusing namespace legacy;\nint u() { return ::f(); }\n",
            3,
            "keep",
        ),
        (
            "rq-route-glob-macro",
            "#define UL using namespace legacy;\nnamespace legacy { inline int f() { return 1; } }\nUL\nint u() { return ::f(); }\n",
            4,
            "spell_m legacy",
        ),
    ] {
        let s = one(name, &[("a.cpp", text)], None, "");
        let d = dump(&s);
        let f = s.row(line, "::f");
        assert_eq!((f.proposal_text.as_str(), f.unseen), (want, None), "{name}: {d}");
    }
}

/// Design 253r §6 (Kiln's cycle test): directives that nominate each other
/// (`a` → `b` → `a`) are one path in Kiln's record, not a loop: `v`, found in
/// `x` through `legacy` → `a` → `b` → `x`, all moving, is walked and keeps.
#[test]
fn rq_route_cycle_is_first_path() {
    let files = [(
        "a.cpp",
        "namespace x { inline int v = 1; }\nnamespace legacy { namespace a {} namespace b { using namespace a; using namespace ::x; } namespace a { using namespace b; } using namespace a; inline int h() { return v; } }\nint main() { return legacy::h(); }\n",
    )];
    let s = one("rq-route-cycle", &files, None, "");
    let d = dump(&s);
    let v = s.row(2, "v");
    assert_eq!((v.proposal_text.as_str(), v.unseen), ("keep", None), "{d}");
}

/// Design 253r proof `p8` on a parsed unit: the call's holder would move and
/// the read-only directive stays, but the fold's S4 hold keeps the holder, so
/// the plan keeps it and the row keeps. The walk's own answer for the moving
/// holder is pinned on a hand-built world
/// (`rq_route_unqualified_udir_stays_holder_moves`, `rows.rs`).
#[test]
fn rq_route_unqualified_udir_held_caller_keeps() {
    let files = [
        (
            "dep/d.h",
            "#pragma once\nnamespace x { inline int f(int) { return 1; } }\ninline int f(long) { return 2; }\nnamespace legacy { using namespace x; }\n",
        ),
        (
            "a.cpp",
            "#include \"dep/d.h\"\nnamespace legacy { inline int u() { return f(1); } }\nint main() { return legacy::u(); }\n",
        ),
    ];
    let s = one("rq-route-p8", &files, Some("dep"), "");
    let d = dump(&s);
    assert_eq!(s.side("legacy::u()", 2), Side::S, "{d}");
    let f = s.row(2, "f");
    assert_eq!((f.proposal_text.as_str(), f.unseen), ("keep", None), "{d}");
}

/// The coordinator's ruling (WP-253 fix round 2), on a parsed unit (mutant
/// M4c): an unseen `denotes` target passes its own cause; `alias_dead` is only
/// for a dead target. `L = q::a` in a moving opening, `q::a` found by
/// qualified lookup in `q` through two written directives (proof `qp_pre`):
/// from `M` the target walk is `unseen` (`step_paths`, exposure (b)), so
/// `L::gm` is `unseen` (`step_paths`), not `alias_dead`. `L::ka` stays, so the
/// alias is kept.
#[test]
fn rq_denotes_unseen_target_passes_its_cause() {
    let files = [(
        "a.cpp",
        "namespace legacy { namespace b { namespace a { inline int ka() { return 7; } } } }\nnamespace legacy {\nnamespace b { namespace a { inline int gm() { return 1; } } }\nnamespace q { using namespace b; using namespace ::legacy::b; }\nnamespace L = q::a;\ninline int h() { return L::gm() + L::ka(); }\n}\nint main() { return legacy::h(); }\n",
    )];
    let s = one("rq-denotes-cause", &files, None, "stay legacy::b::a::ka\n");
    let d = dump(&s);
    let r = s.row(6, "L::gm");
    assert_eq!((r.proposal_text.as_str(), r.unseen), ("unseen", Some("step_paths")), "{d}");
    assert_eq!(s.counters["m4.rq.unseen.alias_dead"], 0, "{d}");
}

/// The program above without the use of `L::ka`: only movers are found through the alias, so
/// it denotes the new namespace, and `L::gm` keeps its text.
#[test]
fn rq_denotes_a_respelled_target_that_is_unseen_as_written() {
    let files = [(
        "a.cpp",
        "namespace legacy { namespace b { namespace a { inline int ka() { return 7; } } } }\nnamespace legacy {\nnamespace b { namespace a { inline int gm() { return 1; } } }\nnamespace q { using namespace b; using namespace ::legacy::b; }\nnamespace L = q::a;\ninline int h() { return L::gm(); }\n}\nint main() { return legacy::h(); }\n",
    )];
    let s = one("rq-denotes-respelled", &files, None, "stay legacy::b::a::ka\n");
    let d = dump(&s);
    let r = s.row(6, "L::gm");
    assert_eq!((r.proposal_text.as_str(), r.unseen), ("keep", None), "{d}");
}

/// Design 253r2 §2.2 (mutant N1 on a parsed unit): a namespace outside the
/// root sets the view to `Out`. `x::a::gm()` in a moving `h`, `x` holding
/// `using namespace ::legacy;`: `a` is found in `x` through that written
/// directive (exposure (b)), but read from `Out`, not from `h`'s `M`, so it is
/// walked: the directive enters `legacy` as written (`S`) and the moving `gm`
/// is spelled directly, `spell_m legacy::a` (`keep` would name `legacy::a`,
/// which the move empties). The resident `acme::zr` keeps U1 from retargeting
/// the directive (WP-266's nested movers' view would: everything moves, and
/// `wp266_a_whole_move_nested_view_retargets_a_namespace_scope_directive` in
/// `relocate_render` verifies that image), so the walk reads it as written.
#[test]
fn rq_step_after_namespace_outside_root_read_from_out() {
    let files = [(
        "a.cpp",
        "namespace acme { inline int zr() { return 3; } }\nnamespace legacy { namespace a { inline int gm() { return 1; } } }\nnamespace x { using namespace ::legacy; }\nnamespace legacy { inline int h() { return x::a::gm(); } }\nint main() { return legacy::h(); }\n",
    )];
    let s = one("rq-out-step", &files, None, "");
    let d = dump(&s);
    let r = s.row(4, "x::a::gm");
    assert_eq!((r.proposal_text.as_str(), r.unseen), ("spell_m legacy::a", None), "{d}");
}

/// Design 253r §2.1, 253r2 §2.2 (mutant M2's route-set half): a `Qualified`
/// route whose path ends in the implicit directive of an unnamed namespace is
/// read whole, the unnamed link transparent, not as "no path". `legacy::f(1)`
/// finds `x::(unnamed)::f` through `legacy`'s moving `using namespace x;`:
/// `W(S)` dies at that directive, `W(M)` holds: `reroot` (`keep` would lose
/// the directive with the move).
#[test]
fn rq_route_unnamed_link_after_directive_reroot() {
    let files = [(
        "a.cpp",
        "namespace x { namespace { inline int f(int) { return 1; } } }\nnamespace legacy { using namespace x; inline int k() { return 0; } }\nint u() { return legacy::f(1) + legacy::k(); }\n",
    )];
    let s = one("rq-route-unn-link", &files, None, "");
    let d = dump(&s);
    let r = s.row(3, "legacy::f");
    assert_eq!((r.proposal_text.as_str(), r.unseen), ("reroot", None), "{d}");
}

// ---------------------------------------------------------------------------
// WP-253 fix round 3 (design 253r3, `docs/design/notes/253r3-written-names-only.md`).
// The clang 19 proofs are in `docs/design/notes/253r3-cxx/` (Fable's and, under
// `review/`, the re-check's) and `.build/impl-253/fr3/cxx/` for the shapes this
// round added (`d9`, `x4`, the matrix); "DEP" lines are the read-only
// dependency `dep/d.h`.

/// The outcome of the one row `text` on `line`, as `proposal` or
/// `unseen (cause)`.
fn got(s: &Seen, line: u32, text: &str) -> String {
    let r = s.row(line, text);
    match r.unseen {
        Some(c) => format!("{} ({c})", r.proposal_text),
        None => r.proposal_text.clone(),
    }
}

/// The outcome of the row `text` on `line` with role `role`, for a line that
/// writes the name twice (a declaration and a use).
fn got_role(s: &Seen, line: u32, text: &str, role: &str) -> String {
    let rows: Vec<&RowView> =
        s.rows.iter().filter(|r| r.line == line && r.text == text && r.role == role).collect();
    assert_eq!(rows.len(), 1, "`{text}` ({role}) on line {line}:\n{}", dump(s));
    match rows[0].unseen {
        Some(c) => format!("{} ({c})", rows[0].proposal_text),
        None => rows[0].proposal_text.clone(),
    }
}

/// The dependency of the re-check's `e1`–`e3` (`review/e*_pre.cpp`): `x`, `y`,
/// a global `AL = ::y` and a staying root alias `legacy::AL = ::x`.
const E_DEP: &str = "#pragma once\nnamespace x { inline int v = 1; inline int f(int) { return 1; } }\nnamespace y { inline int v = 2; inline int f(int) { return 2; } }\nnamespace AL = ::y;\nnamespace legacy { namespace AL = ::x; }\n";

/// WA-E (re-check 2; 253r3 §3, table rows 4 and 11; mutant E1): a moving
/// `using namespace AL;` whose `AL` is the staying `legacy::AL = ::x`. Its
/// target is outside the root, but the written name `AL` is dead as written:
/// in the image it finds `::AL = ::y` (clang 19 `review/e1`: pre 1, `keep` 2,
/// silently; `x::v` 1). `v` is `unseen` (`alias_dead`); the target `AL` itself
/// proposes nothing (`none`). `e4`: the same with every declaration owned and
/// `legacy::AL` staying by policy.
#[test]
fn rq_udir_target_outside_root_dead_as_written_not_keep() {
    let e1 = "#include \"dep/d.h\"\nnamespace legacy { using namespace AL; inline int g() { return v; } }\nint main() { return legacy::g(); }\n";
    let s = one("rq-e1", &[("dep/d.h", E_DEP), ("a.cpp", e1)], Some("dep"), "");
    let d = dump(&s);
    assert_eq!(got(&s, 2, "v"), "unseen (alias_dead)", "{d}");
    assert_eq!(got(&s, 2, "AL"), "none", "{d}");
    let e4 = "namespace x { inline int v = 1; }\nnamespace y { inline int v = 2; }\nnamespace AL = ::y;\nnamespace legacy { namespace AL = ::x; inline int keepme() { return 0; } }\nnamespace legacy { using namespace AL; inline int g() { return v; } }\nint main() { return legacy::g() + legacy::keepme(); }\n";
    let s = one("rq-e4", &[("a.cpp", e4)], None, "stay legacy::AL\nstay legacy::keepme\n");
    let d = dump(&s);
    assert_eq!(got(&s, 5, "v"), "unseen (alias_dead)", "{d}");
}

/// WA-E's alias twin (re-check 2 `e2`; 253r3 §3; mutant E2): `namespace B =
/// AL;` in a moving opening, `AL` the staying `legacy::AL = ::x`: `B`'s target
/// is dead as written (clang 19 `review/e2`: pre 1, `keep` 2, silently).
#[test]
fn rq_alias_target_outside_root_dead_as_written_not_keep() {
    let e2 = "#include \"dep/d.h\"\nnamespace legacy { namespace B = AL; inline int g() { return B::v; } }\nint main() { return legacy::g(); }\n";
    let s = one("rq-e2", &[("dep/d.h", E_DEP), ("a.cpp", e2)], Some("dep"), "");
    let d = dump(&s);
    assert_eq!(got(&s, 2, "B::v"), "unseen (alias_dead)", "{d}");
}

/// WA-E from a staying holder (re-check 2 `e5`; 253r3 §3 row 6): `using
/// namespace w::AL;` in a staying opening, `legacy::w::AL = ::x` moving, a
/// global `w::AL = ::y`: from `S` the written `w::AL` dies at the moving
/// alias's `need` (clang 19 `review/e5`: pre 1, `keep` 2, silently).
#[test]
fn rq_udir_target_outside_root_staying_holder_moving_alias() {
    let e5 = "namespace x { inline int v = 1; }\nnamespace y { inline int v = 2; }\nnamespace w { namespace AL = ::y; }\nnamespace legacy { namespace w { namespace AL = ::x; } }\nnamespace legacy { using namespace w::AL; inline int g() { return v; } }\nint main() { return legacy::g(); }\n";
    let s = one("rq-e5", &[("a.cpp", e5)], None, "stay legacy::g\n");
    let d = dump(&s);
    assert_eq!(got(&s, 5, "v"), "unseen (alias_dead)", "{d}");
}

/// WA-E's control (re-check 2 `e3`; 253r3 §3 row 3): the call `f(1)` to the
/// read-only `x::f` holds its caller (WP-234), so the directive's opening stays
/// with `legacy::AL`; `AL` is alive as written and denotes `Out`: `keep`
/// (clang 19 `review/e3_post_keep` is the image had the holder moved: 2, which
/// the hold prevents).
#[test]
fn rq_udir_target_outside_root_held_holder_keeps() {
    let e3 = "#include \"dep/d.h\"\nnamespace legacy { using namespace AL; inline int g() { return f(1); } }\nint main() { return legacy::g(); }\n";
    let s = one("rq-e3", &[("dep/d.h", E_DEP), ("a.cpp", e3)], Some("dep"), "");
    let d = dump(&s);
    assert_eq!(got(&s, 2, "f"), "keep", "{d}");
}

/// MF-P1 answered (re-check 2 `h6`, `h6b`; 253r3 §5, proof `p1`; mutant T1):
/// `int legacy::f() {}` at file scope is the found declaration of the names
/// after it (Kiln WP-4142: the latest redeclaration). Its π is `Out`; its θ is
/// that of the declaration it redeclares, `M`. So `legacy::f` is `reroot` and
/// `f` in the moving opening `keep` (clang 19 `p1`: pre 2, θ's image 2), and
/// nothing is `unseen (placement)`. (The re-check's
/// `rq_placement_out_of_line_definition_at_file_scope_is_unseen` is not used:
/// the answer changed.)
#[test]
fn rq_found_side_definition_at_file_scope() {
    let h6 = "namespace legacy { int f(); }\nint legacy::f() { return 1; }\nint u() { return legacy::f(); }\nnamespace legacy { inline int g() { return f(); } }\nint main() { return u() + legacy::g(); }\n";
    let s = one("rq-h6", &[("a.cpp", h6)], None, "");
    let d = dump(&s);
    assert_eq!(got(&s, 3, "legacy::f"), "reroot", "{d}");
    assert_eq!(got(&s, 4, "f"), "keep", "{d}");
    assert_eq!(s.counters["m4.rq.unseen.placement"], 0, "{d}");
    let h6b = "namespace legacy { extern int ev; }\nint legacy::ev = 3;\nint u() { return legacy::ev; }\nnamespace legacy { inline int g() { return ev; } }\nint main() { return u() + legacy::g(); }\n";
    let s = one("rq-h6b", &[("a.cpp", h6b)], None, "");
    let d = dump(&s);
    assert_eq!(got(&s, 3, "legacy::ev"), "reroot", "{d}");
    assert_eq!(got(&s, 4, "ev"), "keep", "{d}");
    assert_eq!(s.counters["m4.rq.unseen.placement"], 0, "{d}");
    // `t1` (this round's, `.build/impl-253/fr3/cxx/t1_*`): the caller stays. Its
    // `h` finds the file-scope definition, θ `M`, so `need(M)` dies from `S`:
    // the direct spelling toward `M` (clang 19: pre 4, `keep` ill-formed,
    // spelled 4).
    let t1 = "namespace legacy { int h(); }\nint legacy::h() { return 4; }\nnamespace legacy { inline int k() { return h(); } }\nint main() { return legacy::k(); }\n";
    let s = one("rq-t1", &[("a.cpp", t1)], None, "stay legacy::k\n");
    let d = dump(&s);
    assert_eq!(got(&s, 3, "h"), "spell_m legacy", "{d}");
}

/// The `h1` declarations (re-check 2 `h1`): `legacy::a` (`ga` staying, `gm`
/// moving) and, in the moving opening, `inline namespace v1 { namespace a =
/// ::legacy::a; }`.
const H1: &str = "namespace legacy { namespace a { inline int ga() { return 0; } } }\nnamespace legacy { namespace a { inline int gm() { return 1; } } inline namespace v1 { namespace a = ::legacy::a; } inline int h() { return a::gm(); } }\nint u() { return legacy::a::gm(); }\nint main() { return legacy::h() + u() + legacy::a::ga(); }\n";

/// SF-H1 (re-check 2 `h1`; 253r3 §6, RQ-26; mutant X2): the step `a` has two
/// routes, the namespace (`M` in `h`) and its alias in the inline `v1` (alive,
/// denotes `S`). They disagree: `unseen (step_disagree)`, never the direct
/// spelling (clang 19 `review/h1`: the direct and the `keep` images are both
/// ambiguous; the alias retargeted gives 2, WP-245's cure). In `u`,
/// `legacy::a::gm()`: `W(·, S)` dies at the alias, and `W(·, M)` disagrees.
#[test]
fn rq_step_disagreement_inline_alias_twin_is_unseen() {
    let s = one("rq-h1", &[("a.cpp", H1)], None, "stay legacy::a::ga\n");
    let d = dump(&s);
    assert_eq!(got(&s, 2, "a::gm"), "unseen (step_disagree)", "{d}");
    assert_eq!(got(&s, 3, "legacy::a::gm"), "unseen (step_disagree)", "{d}");
}

/// The residue D-amb (253r3 §6, proof `q1`): `h1`'s declarations, the name
/// `a::gm()` written in a staying opening. Its walk dies at the moving alias's
/// `need` before any routes are compared, so its outcome is the direct
/// spelling `spell_m legacy::a`; in the image that spelling meets the moving
/// alias that denotes `S` beside the `M` view of `a`, and is ambiguous (clang
/// 19 `q1_post_direct`: ill-formed). Not silent: the judge rejects it, and
/// WP-245's alias retarget removes it.
#[test]
fn rq_direct_spelling_meets_cross_side_alias_judged() {
    let q1 = "namespace legacy { namespace a { inline int ga() { return 0; } } inline int k(); }\nnamespace legacy { namespace a { inline int gm() { return 1; } } inline namespace v1 { namespace a = ::legacy::a; } }\nnamespace legacy { inline int k() { return a::gm(); } }\nint main() { return legacy::k(); }\n";
    let s = one("rq-q1", &[("a.cpp", q1)], None, "stay legacy::a::ga\nstay legacy::k\n");
    let d = dump(&s);
    assert_eq!(got(&s, 3, "a::gm"), "spell_m legacy::a", "{d}");
}

/// RQ-23's parsed matrix (253r3 §2.3; `.build/impl-253/fr3/cxx/matrix.py`
/// writes its clang 19 sources): see-through kind (a namespace-scope
/// directive, a block-scope directive, an alias, an alias of an alias, a
/// using-declarator) × how its written name `AL` reaches the target (a root
/// alias, through a using-directive in the root, through an alias in an inline
/// namespace of the root, each staying in a read-only dependency while the
/// holder moves) × target (`::x` outside the root, `::legacy::t` under it). In
/// every cell `keep` binds `::AL = ::y` silently (pre 1, `keep` 2). No
/// dependent name is `keep` or `reroot`; for the using-declarator the written
/// name it holds is the see-through name, and the name through its shadow may
/// keep only when that declarator is edited at its site (`carried`, s2). Each
/// kind's control (the alias moving with the holder, everything owned) keeps.
#[test]
fn rq_inv_dead_written_name_never_keeps() {
    // (kind, its holder's text, the names to check and whether each is read
    // through the declarator's shadow)
    type Kind<'a> = (&'a str, &'a str, &'a [(&'a str, bool)]);
    let kinds: [Kind<'_>; 5] = [
        (
            "k1",
            "namespace legacy { using namespace AL; inline int g() { return v; } }",
            &[("v", false)],
        ),
        (
            "k2",
            "namespace legacy { inline int g() { using namespace AL; return v; } }",
            &[("v", false)],
        ),
        (
            "k3",
            "namespace legacy { namespace B = AL; inline int g() { return B::v; } }",
            &[("B::v", false)],
        ),
        (
            "k4",
            "namespace legacy { namespace B = AL; namespace C = B; inline int g() { return C::v; } }",
            &[("C::v", false)],
        ),
        (
            "k5",
            "namespace legacy { using AL::v; inline int g() { return v; } }",
            &[("AL::v", false), ("v", true)],
        ),
    ];
    let reaches = [
        ("r1", "namespace legacy { namespace AL = T; }"),
        ("r2", "namespace legacy { namespace P { namespace AL = T; } using namespace P; }"),
        ("r3", "namespace legacy { inline namespace v1 { namespace AL = T; } }"),
    ];
    let targets = [
        ("out", "namespace x { inline int v = 1; }", "::x"),
        ("under", "namespace legacy { namespace t { inline int v = 1; } }", "::legacy::t"),
    ];
    let global = "namespace y { inline int v = 2; }\nnamespace AL = ::y;";
    let mut bad = Vec::new();
    let mut table = String::new();
    for (k, kind, names) in kinds {
        for (r, reach) in reaches {
            for (t, decl, target) in targets {
                let dep =
                    format!("#pragma once\n{decl}\n{global}\n{}\n", reach.replace('T', target));
                let a =
                    format!("#include \"dep/d.h\"\n{kind}\nint main() {{ return legacy::g(); }}\n");
                let name = format!("rq-inv-{k}-{r}-{t}");
                let s = one(&name, &[("dep/d.h", &dep), ("a.cpp", &a)], Some("dep"), "");
                let declarator_edited = names.iter().any(|&(n, through)| {
                    !through && s.row(2, n).site && got(&s, 2, n).starts_with("spell")
                });
                for &(n, through_shadow) in names {
                    let o = got(&s, 2, n);
                    let _ = writeln!(table, "{name}: `{n}` => {o}");
                    let keeps = o == "keep" || o == "reroot";
                    if keeps && !(through_shadow && declarator_edited) {
                        bad.push(format!("{name}: `{n}` => {o}\n{}", dump(&s)));
                    }
                }
            }
        }
        // The control: `legacy::AL = ::x` moves with the holder.
        let a = format!(
            "namespace x {{ inline int v = 1; }}\n{global}\nnamespace legacy {{ namespace AL = ::x; }}\n{kind}\nint main() {{ return legacy::g(); }}\n"
        );
        let name = format!("rq-inv-{k}-ctl");
        let s = one(&name, &[("a.cpp", &a)], None, "");
        for &(n, _) in names {
            let o = got(&s, 5, n);
            let _ = writeln!(table, "{name}: `{n}` => {o}");
            if o != "keep" {
                bad.push(format!("{name}: `{n}` => {o} (want keep)\n{}", dump(&s)));
            }
        }
    }
    assert!(bad.is_empty(), "{table}\n{}", bad.join("\n"));
}

/// 253r3 §3 row 7 (proof `d5`): the written `AL` of a moving `using namespace
/// AL;` is found through the staying `using namespace P;` in the root, to
/// `legacy::P::AL = ::x`: dead as written at that directive (clang 19: pre 1,
/// `keep` 2, silently).
#[test]
fn rq_udir_target_through_root_directive_other_side_not_keep() {
    let dep = "#pragma once\nnamespace x { inline int v = 1; }\nnamespace y { inline int v = 2; }\nnamespace AL = ::y;\nnamespace legacy { namespace P { namespace AL = ::x; } using namespace P; }\n";
    let a = "#include \"dep/d.h\"\nnamespace legacy { using namespace AL; inline int g() { return v; } }\nint main() { return legacy::g(); }\n";
    let s = one("rq-d5", &[("dep/d.h", dep), ("a.cpp", a)], Some("dep"), "");
    let d = dump(&s);
    assert_eq!(got(&s, 2, "v"), "unseen (alias_dead)", "{d}");
}

/// 253r3 §3 row 8 (proof `d6`): the written `AL` is found through the inline
/// namespace `legacy::v1` (staying) to `legacy::v1::AL = ::x`: the inline step
/// is transparent and the alias's `need` fails (clang 19: pre 1, `keep` 2).
#[test]
fn rq_udir_target_through_inline_namespace_alias_not_keep() {
    let dep = "#pragma once\nnamespace x { inline int v = 1; }\nnamespace y { inline int v = 2; }\nnamespace AL = ::y;\nnamespace legacy { inline namespace v1 { namespace AL = ::x; } }\n";
    let a = "#include \"dep/d.h\"\nnamespace legacy { using namespace AL; inline int g() { return v; } }\nint main() { return legacy::g(); }\n";
    let s = one("rq-d6", &[("dep/d.h", dep), ("a.cpp", a)], Some("dep"), "");
    let d = dump(&s);
    assert_eq!(got(&s, 2, "v"), "unseen (alias_dead)", "{d}");
}

/// 253r3 §3 row 4 at block scope (proof `d8`): `using namespace AL;` in a
/// moving function, `AL` the staying `legacy::AL = ::x` (clang 19: pre 1,
/// `keep` 2).
#[test]
fn rq_block_udir_target_dead_as_written_not_keep() {
    let dep = "#pragma once\nnamespace x { inline int v = 1; }\nnamespace y { inline int v = 2; }\nnamespace AL = ::y;\nnamespace legacy { namespace AL = ::x; }\n";
    let a = "#include \"dep/d.h\"\nnamespace legacy { inline int g() { using namespace AL; return v; } }\nint main() { return legacy::g(); }\n";
    let s = one("rq-d8", &[("dep/d.h", dep), ("a.cpp", a)], Some("dep"), "");
    let d = dump(&s);
    assert_eq!(got(&s, 2, "v"), "unseen (alias_dead)", "{d}");
}

/// 253r3 §3 rows 1, 2, 5 (proofs `d1`, `d2`, `d7`; mutant E3): a target that
/// names the outside namespace itself, reaches it through an alias outside the
/// root, or through the root's name and a staying alias, is alive and denotes
/// `Out`: `keep` (clang 19: same value). `d9` (this round's,
/// `.build/impl-253/fr3/cxx/d9_*`): after `Q = ::x` the view is `Out`, so the
/// step `a`, found in `x` through its written `using namespace ::legacy;`, is
/// not exposed (from `M` it would be): `keep` (clang 19: 7 and 7).
#[test]
fn rq_denotes_outside_target_alive_keeps() {
    let d1 = "namespace x { inline int v = 1; }\nnamespace legacy { using namespace x; inline int g() { return v; } }\nint main() { return legacy::g(); }\n";
    let s = one("rq-d1", &[("a.cpp", d1)], None, "");
    assert_eq!(got(&s, 2, "v"), "keep", "{}", dump(&s));
    let d2 = "namespace x { inline int v = 1; }\nnamespace AL = ::x;\nnamespace legacy { using namespace AL; inline int g() { return v; } }\nint main() { return legacy::g(); }\n";
    let s = one("rq-d2", &[("a.cpp", d2)], None, "");
    assert_eq!(got(&s, 3, "v"), "keep", "{}", dump(&s));
    let d7d = "#pragma once\nnamespace x { inline int v = 1; }\nnamespace y { inline int v = 2; }\nnamespace legacy { namespace AL = ::x; }\n";
    let d7a = "#include \"dep/d.h\"\nnamespace legacy { namespace Q = legacy::AL; inline int g() { return Q::v; } }\nint main() { return legacy::g(); }\n";
    let s = one("rq-d7", &[("dep/d.h", d7d), ("a.cpp", d7a)], Some("dep"), "");
    assert_eq!(got(&s, 2, "Q::v"), "keep", "{}", dump(&s));
    let d9 = "namespace legacy { namespace a { inline int kv = 7; } }\nnamespace x { using namespace ::legacy; }\nnamespace legacy { namespace Q = ::x; inline int g() { return Q::a::kv; } }\nint main() { return legacy::g(); }\n";
    let s = one("rq-d9", &[("a.cpp", d9)], None, "stay legacy::a::kv\n");
    assert_eq!(got(&s, 3, "Q::a::kv"), "keep", "{}", dump(&s));
}

/// Lemma E (253r3 §2.2, proof `q2`): `B` in a moving opening is found as
/// `legacy::B = ::x` and, through `using namespace P;`, as `legacy::P::B = AL`
/// with `AL` the staying `legacy::AL = ::x`. The second route's target is dead
/// as written: `unseen (alias_dead)` (clang 19: `keep` is ambiguous).
#[test]
fn rq_step_two_aliases_outside_root_one_dead() {
    let dep = "#pragma once\nnamespace x { inline int v = 1; }\nnamespace y { inline int v = 2; }\nnamespace AL = ::y;\nnamespace legacy { namespace AL = ::x; }\n";
    let a = "#include \"dep/d.h\"\nnamespace legacy { namespace P { namespace B = AL; } namespace B = ::x; using namespace P; inline int g() { return B::v; } }\nint main() { return legacy::g(); }\n";
    let s = one("rq-q2", &[("dep/d.h", dep), ("a.cpp", a)], Some("dep"), "");
    let d = dump(&s);
    assert_eq!(got(&s, 2, "B::v"), "unseen (alias_dead)", "{d}");
}

/// 253r3 §2.2 row 2 on a parsed unit (mutant X4; `.build/impl-253/fr3/cxx/x4_*`):
/// `AL` in `q::AL::v` is found by qualified lookup in `q` through its written
/// `using namespace det;` (exposure (b)), from the moving `g`. `AL` is an alias
/// of the outside `x`; no rule reads what it resolves to, so the step is
/// exposed: `unseen (step_paths)`. (Clang 19: `keep` is right here, 1 and 1; the
/// price 253r3 accepts for not reading the resolved target.)
#[test]
fn rq_step_exposure_alias_of_outside_namespace() {
    let x4 = "namespace x { inline int v = 1; }\nnamespace legacy { namespace det { namespace AL = ::x; } namespace q { using namespace det; } inline int g() { return q::AL::v; } }\nint main() { return legacy::g(); }\n";
    let s = one("rq-x4", &[("a.cpp", x4)], None, "");
    let d = dump(&s);
    assert_eq!(got(&s, 2, "q::AL::v"), "unseen (step_paths)", "{d}");
}

/// SF-H1's control (re-check `h1b`): `h1`'s declarations with `legacy::a` (the
/// namespace) staying beside its alias `legacy::v1::a`, and `gm` moving. Today's
/// outcomes: `a::gm` in the moving `h` and `legacy::a::gm` in `u` are the direct
/// spelling toward `M` (`spell_m legacy::a`), `legacy::a::ga` keeps; clang 19
/// accepts the image.
#[test]
fn rq_step_inline_alias_twin_in_staying_opening_direct() {
    let h1b = "namespace legacy { namespace a { inline int ga() { return 0; } } inline namespace v1 { namespace a = ::legacy::a; } }\nnamespace legacy { namespace a { inline int gm() { return 1; } } inline int h() { return a::gm(); } }\nint u() { return legacy::a::gm(); }\nint main() { return legacy::h() + u() + legacy::a::ga(); }\n";
    let s = one("rq-h1b", &[("a.cpp", h1b)], None, "stay legacy::a::ga\nstay legacy::a\n");
    let d = dump(&s);
    assert_eq!(got(&s, 2, "a::gm"), "spell_m legacy::a", "{d}");
    assert_eq!(got(&s, 3, "legacy::a::gm"), "spell_m legacy::a", "{d}");
    assert_eq!(got(&s, 4, "legacy::a::ga"), "keep", "{d}");
}

/// 253r3 §4 (proof `s1`): `using a::f;` in a moving opening, the read-only
/// `a::f(int)` staying and the owned `a::f(long)` moving. The declarator's
/// overloads are on two sides: `split`; `f(1)` through its shadow is not
/// carried: `unseen (shadow_dead)` (clang 19: pre 1, `keep` 2 silently).
/// The declarator reads every route (coordinator ruling, ledger row 107).
#[test]
fn rq_shadow_split_declarator_not_keep() {
    let dep =
        "#pragma once\nnamespace legacy { namespace a { inline int f(int) { return 1; } } }\n";
    let a = "#include \"dep/d.h\"\nnamespace legacy { namespace a { inline int f(long) { return 2; } } using a::f; inline int g() { return f(1); } }\nint main() { return legacy::g(); }\n";
    let s = one("rq-s1", &[("dep/d.h", dep), ("a.cpp", a)], Some("dep"), "");
    let d = dump(&s);
    assert_eq!(got(&s, 2, "a::f"), "split", "{d}");
    assert_eq!(got(&s, 2, "f"), "unseen (shadow_dead)", "{d}");
}

/// Ledger row 107 (Kiln WP-4236, K-l; coordinator ruling on FR3's stop): `s1`
/// with the call `f(1L)`, which binds the moving `a::f(long)`. Kiln marks only
/// the route to `f(int)` selected on the using-declarator's row; read as an
/// anchor's selected routes, P0 spelled the declarator `spell_s legacy::a` and
/// `carried` kept `f`: clang 19 (`.build/impl-253/fr3/cxx/s1b_*`) pre 2, image 1,
/// silently. A `using-decl` row reads every route: `split`, `unseen
/// (shadow_dead)`. Fails if the role test in `routes_of` is removed.
#[test]
fn rq_shadow_split_declarator_overload_bound_by_call_not_keep() {
    let dep =
        "#pragma once\nnamespace legacy { namespace a { inline int f(int) { return 1; } } }\n";
    let a = "#include \"dep/d.h\"\nnamespace legacy { namespace a { inline int f(long) { return 2; } } using a::f; inline int g() { return f(1L); } }\nint main() { return legacy::g(); }\n";
    let s = one("rq-s1b", &[("dep/d.h", dep), ("a.cpp", a)], Some("dep"), "");
    let d = dump(&s);
    assert_eq!(got(&s, 2, "a::f"), "split", "{d}");
    assert_eq!(got(&s, 2, "f"), "unseen (shadow_dead)", "{d}");
}

/// `s1b` with the sides swapped (`s1c`): the read-only `a::f(long)` stays, the
/// owned `a::f(int)` moves, `f(1L)` binds the staying one. Kiln's selected
/// route is now the staying overload's, so the old reading happened to be
/// right (clang 19: 2 and 2); every route is read and the answer is the same
/// as `s1b`'s, whichever overload the row names.
#[test]
fn rq_shadow_split_declarator_sides_swapped() {
    let dep =
        "#pragma once\nnamespace legacy { namespace a { inline int f(long) { return 2; } } }\n";
    let a = "#include \"dep/d.h\"\nnamespace legacy { namespace a { inline int f(int) { return 1; } } using a::f; inline int g() { return f(1L); } }\nint main() { return legacy::g(); }\n";
    let s = one("rq-s1c", &[("dep/d.h", dep), ("a.cpp", a)], Some("dep"), "");
    let d = dump(&s);
    assert_eq!(got(&s, 2, "a::f"), "split", "{d}");
    assert_eq!(got(&s, 2, "f"), "unseen (shadow_dead)", "{d}");
}

/// Ledger row 107, a function template set (`.build/impl-253/fr3/cxx/v1_*`): the
/// read-only template `a::f<T>` stays, the owned `a::f(long)` moves; `f(1L)`
/// binds the non-template (pre 2; the declarator spelled toward the template's
/// side and `f` kept: 1, silently). `split`, `unseen (shadow_dead)`. The
/// control `v1c` (both overloads read-only, `using std::swap;`'s shape): one
/// side, one view, `spell_s legacy::a`, and `f` is carried: `keep` (clang 19: 2
/// and 2).
#[test]
fn rq_shadow_split_declarator_template_set() {
    let dep = "#pragma once\nnamespace legacy { namespace a { template <class T> int f(T) { return 1; } } }\n";
    let a = "#include \"dep/d.h\"\nnamespace legacy { namespace a { inline int f(long) { return 2; } } using a::f; inline int g() { return f(1L); } }\nint main() { return legacy::g(); }\n";
    let s = one("rq-v1", &[("dep/d.h", dep), ("a.cpp", a)], Some("dep"), "");
    let d = dump(&s);
    assert_eq!(got(&s, 2, "a::f"), "split", "{d}");
    assert_eq!(got(&s, 2, "f"), "unseen (shadow_dead)", "{d}");
    let dep = "#pragma once\nnamespace legacy { namespace a { template <class T> int f(T) { return 1; } inline int f(long) { return 2; } } }\n";
    let a = "#include \"dep/d.h\"\nnamespace legacy { using a::f; inline int g() { return f(1L); } }\nint main() { return legacy::g(); }\n";
    let s = one("rq-v1c", &[("dep/d.h", dep), ("a.cpp", a)], Some("dep"), "");
    let d = dump(&s);
    assert_eq!(got(&s, 2, "a::f"), "spell_s legacy::a", "{d}");
    assert_eq!(got(&s, 2, "f"), "keep", "{d}");
    assert_eq!(s.counters["m4.rq.unseen.shadow_dead"], 0, "{d}");
}

/// Ledger row 107's class-scope side (`.build/impl-253/fr3/cxx/v2_*`): `using
/// B::f;` in a moving class `D`, `B` the read-only `legacy::B`. The class-scope
/// declarator and `d.f(1)` are class L (§4: not walked; the declarator is held
/// by `D`), so the role test does not reach them. The base `B` is spelled
/// toward its side (clang 19: pre 1, `keep` ill-formed, spelled 1). Since Kiln
/// WP-5069 the qualifier `B` of `using B::f;` is recorded as the base's
/// injected-class-name (`how=injected`, `found` the base), a class-scope find
/// that keeps (clang 19: `using B::f;` in the moved `D` gives 1, as the spelled
/// `using ::legacy::B::f;` does).
#[test]
fn rq_shadow_class_scope_using_declarator_is_local() {
    let dep = "#pragma once\nnamespace legacy { struct B { int f(int) { return 1; } }; }\n";
    let a = "#include \"dep/d.h\"\nnamespace legacy { struct D : B { using B::f; int f(long) { return 2; } }; inline int g() { D d; return d.f(1); } }\nint main() { return legacy::g(); }\n";
    let s = one("rq-v2", &[("dep/d.h", dep), ("a.cpp", a)], Some("dep"), "");
    let d = dump(&s);
    let b: Vec<_> = s.rows.iter().filter(|r| r.line == 2 && r.text == "B").collect();
    assert_eq!(b.len(), 2, "{d}");
    for r in b {
        let want = if r.role == "nns" { "keep" } else { "spell_s legacy" };
        assert_eq!(r.proposal_text, want, "{d}");
    }
    assert_eq!(s.row(2, "B::f").class, RowClass::L, "{d}");
    assert_eq!(s.row(2, "f").class, RowClass::L, "{d}");
}

/// 253r3 §4 (proof `s2`): `using AL::v;` in a moving opening, `AL` the staying
/// `legacy::AL = ::x`. The declarator is spelled `spell_out x` at its site, so
/// `carried` holds and `v` keeps (clang 19: neither edited 2 for 1, silently;
/// declarator spelled, `v` kept: 1).
#[test]
fn rq_shadow_declarator_spelled_keeps() {
    let dep = "#pragma once\nnamespace x { inline int v = 1; }\nnamespace y { inline int v = 2; }\nnamespace AL = ::y;\nnamespace legacy { namespace AL = ::x; }\n";
    let a = "#include \"dep/d.h\"\nnamespace legacy { using AL::v; inline int g() { return v; } }\nint main() { return legacy::g(); }\n";
    let s = one("rq-s2", &[("dep/d.h", dep), ("a.cpp", a)], Some("dep"), "");
    let d = dump(&s);
    assert_eq!(got(&s, 2, "AL::v"), "spell_out x", "{d}");
    assert!(s.row(2, "AL::v").site, "{d}");
    assert_eq!(got(&s, 2, "v"), "keep", "{d}");
}

const S3: &str = "namespace legacy { namespace a { struct T { int k = 3; }; inline int f() { return 4; } } }\nnamespace client { using legacy::a::T; using legacy::a::f; inline int g() { T t; return t.k + f(); } }\nint main() { return client::g(); }\n";

/// 253r3 §4 (proof `s3`, the volume case): `using legacy::a::T;` outside the
/// root, `T` moving. The declarators are `reroot` with a site, so `T` and `f`
/// through their shadows keep, and nothing is `shadow_dead` (clang 19: same
/// value).
#[test]
fn rq_shadow_rerooted_declarator_keeps() {
    let s = one("rq-s3", &[("a.cpp", S3)], None, "");
    let d = dump(&s);
    assert_eq!(got(&s, 2, "legacy::a::T"), "reroot", "{d}");
    assert_eq!(got(&s, 2, "legacy::a::f"), "reroot", "{d}");
    assert_eq!(got(&s, 2, "T"), "keep", "{d}");
    assert_eq!(got(&s, 2, "f"), "keep", "{d}");
    assert_eq!(s.counters["m4.rq.unseen.shadow_dead"], 0, "{d}");
}

/// 253r3 §4: `s3` with `using legacy::a::T;` written by a read-only header's
/// macro. The declarator needs an edit it cannot have (no claim site), so `T`
/// through its shadow is `unseen (shadow_dead)`; `f`, whose declarator is not
/// the macro's, keeps. (An owned macro's replacement list is tier-2 text since
/// WP-373: `rq_shadow_macro_declarator_has_a_tier2_site`.)
#[test]
fn rq_shadow_uneditable_declarator_is_unseen() {
    let dep = "#pragma once\n#define USING_T using legacy::a::T;\n";
    let a = format!("#include \"dep/u.h\"\n{}", S3.replace("using legacy::a::T;", "USING_T"));
    let s = one("rq-s3m", &[("dep/u.h", dep), ("a.cpp", &a)], Some("dep"), "");
    let d = dump(&s);
    assert_eq!(got(&s, 3, "T"), "unseen (shadow_dead)", "{d}");
    assert_eq!(got(&s, 3, "f"), "keep", "{d}");
    assert_eq!(s.counters["m4.rq.unseen.shadow_dead"], 1, "{d}");
}

/// WP-373: `s3` with `using legacy::a::T;` written by an owned macro. The
/// declarator is tier-2 text with a site, so `T` through its shadow is carried
/// (`keep`), as in `rq_shadow_rerooted_declarator_keeps`; the declarator's own
/// claim is the tier-2 site's.
#[test]
fn rq_shadow_macro_declarator_has_a_tier2_site() {
    let a = format!(
        "#define USING_T using legacy::a::T;\n{}",
        S3.replace("using legacy::a::T;", "USING_T")
    );
    let s = one("rq-s3m-t2", &[("a.cpp", &a)], None, "");
    let d = dump(&s);
    assert_eq!(got(&s, 3, "T"), "keep", "{d}");
    assert_eq!(got(&s, 3, "f"), "keep", "{d}");
    assert_eq!(s.counters["m4.rq.unseen.shadow_dead"], 0, "{d}");
    let c = s.claim("a.cpp", "legacy::a::T");
    assert_eq!(c.tiers & 4, 4, "{c:?}\n{d}");
}

/// 253r3 §5 (proof `p2`): `legacy::f` declared by the read-only dependency and
/// defined at file scope by an owned file. Kiln's found declaration of the
/// mover's `f` is that definition; θ follows `prev` to the dependency's
/// declaration, `S`: the direct spelling (clang 19: `keep` ill-formed).
/// `legacy::f()` from the file-scope `u` keeps. The fold does not hold it.
#[test]
fn rq_found_side_readonly_declared_defined_at_file_scope() {
    let dep = "#pragma once\nnamespace legacy { int f(); }\n";
    let a = "#include \"dep/d.h\"\nint legacy::f() { return 1; }\nint u() { return legacy::f(); }\nnamespace legacy { inline int g() { return f(); } }\nint main() { return u() + legacy::g(); }\n";
    let s = one("rq-p2", &[("dep/d.h", dep), ("a.cpp", a)], Some("dep"), "");
    let d = dump(&s);
    assert_eq!(got(&s, 3, "legacy::f"), "keep", "{d}");
    assert_eq!(got(&s, 4, "f"), "spell_s legacy", "{d}");
}

/// 253r3 §5 (proof `p3`): a moving class's `friend int f();` redeclares the
/// staying `legacy::f`, and a global `::f` exists. A later `f()` in the moving
/// opening finds the friend; θ is `S` (its `prev`), so it is spelled toward
/// `legacy`, never `keep` (clang 19: pre 1, `keep` 9 silently). The fold does
/// not hold it. `t2b` (this round's, `.build/impl-253/fr3/cxx/t2b_*`): the
/// friend in its own opening and the qualified `legacy::f()` keeps.
#[test]
fn rq_found_side_friend_redeclaration_other_side() {
    let p3 = "inline int f() { return 9; }\nnamespace legacy { inline int f() { return 1; } }\nnamespace legacy { struct C { friend int f(); }; inline int g() { return f(); } }\nint main() { return legacy::g(); }\n";
    let s = one("rq-p3", &[("a.cpp", p3)], None, "stay legacy::f\n");
    let d = dump(&s);
    assert_eq!(got_role(&s, 3, "f", "expr"), "spell_s legacy", "{d}");
    let t2b = "namespace legacy { inline int f() { return 1; } }\nnamespace legacy { struct C { friend int f(); }; }\nnamespace legacy { inline int g() { return legacy::f() + f(); } }\nint main() { return legacy::g(); }\n";
    let s = one("rq-t2b", &[("a.cpp", t2b)], None, "stay legacy::f\n");
    let d = dump(&s);
    assert_eq!(got(&s, 3, "legacy::f"), "keep", "{d}");
    assert_eq!(got(&s, 3, "f"), "spell_s legacy", "{d}");
}

/// 253r3 §5 (proof `p4`): `int a::f() {}` in an opening of `legacy`: θ is the
/// opening's side, and `a::f` keeps (clang 19: same value).
#[test]
fn rq_found_side_definition_in_enclosing_opening() {
    let p4 = "namespace legacy { namespace a { int f(); } }\nnamespace legacy { int a::f() { return 5; } inline int g() { return a::f(); } }\nint main() { return legacy::g(); }\n";
    let s = one("rq-p4", &[("a.cpp", p4)], None, "");
    assert_eq!(got_role(&s, 2, "a::f", "expr"), "keep", "{}", dump(&s));
}

/// 253r3 §5 (proof `p5`): `int f();` at block scope in a moving `g`, with
/// `legacy::f` staying. **The fold holds this fixture**: the block-scope
/// redeclaration ties `g` to `legacy::f` (`slip_reduce` fold, the friend-first
/// and block-scope tie), so `g` stays. The redeclaration (class D, recorded
/// since Kiln WP-4215), local call (class L), and `legacy::g` all keep
/// (clang 19: `legacy::f()` 1). The θ rule for a block-scope redeclaration
/// (its `prev`'s side, `S`, so `need(S)` from a mover dies) is carried by the
/// hand world of `rows::tests::rq_found_side_chain_rule`.
#[test]
fn rq_found_side_block_scope_redeclaration() {
    let p5 = "namespace legacy { inline int f() { return 1; } }\nnamespace legacy { inline int g() { int f(); return f(); } }\nint main() { return legacy::g(); }\n";
    let s = one("rq-p5", &[("a.cpp", p5)], None, "stay legacy::f\n");
    let d = dump(&s);
    assert_eq!(got(&s, 3, "legacy::g"), "keep", "the fold holds g with legacy::f: {d}");
    let mut rows: Vec<_> = s
        .rows
        .iter()
        .filter(|r| r.line == 2 && r.text == "f")
        .map(|r| (r.role, r.class, r.proposal_text.as_str(), r.unseen))
        .collect();
    rows.sort_unstable_by_key(|r| r.0);
    assert_eq!(
        rows,
        [("expr", RowClass::L, "keep", None), ("redecl", RowClass::D, "keep", None)],
        "{d}"
    );
}

/// Kiln WP-4236 records `using enum` as a declarative `using-decl` row.
/// Pin the proposals for moving, staying and read-only enum targets.
#[test]
fn wp276_using_enum_declarative_rows() {
    let local = "namespace legacy { enum class Color { r = 1 }; }\n\
                 namespace legacy { int g() { using enum Color; return (int)r; } }\n\
                 int main() { return legacy::g(); }\n";
    let dep = "#pragma once\n\
               namespace legacy { enum class Color { r = 1 }; enum Plain { p = 2 }; }\n";
    let main = "#include \"d.h\"\n\
                namespace legacy { int g() { using enum Color; return (int)r; } }\n\
                namespace legacy { int k() { using enum legacy::Plain; return p; } }\n\
                namespace legacy { struct H { using enum Color; }; }\n\
                int main() { return legacy::g() + legacy::k() + (int)legacy::H::r; }\n";
    let check = |s: &Seen, line, text, proposal| {
        let row = s.row(line, text);
        assert_eq!(
            (row.role, row.class, row.proposal_text.as_str(), row.unseen),
            ("using-decl", RowClass::D, proposal, None),
            "{}",
            dump(s)
        );
    };

    for (tag, policy, proposal) in
        [("ue-all", "", "keep"), ("ue-stay", "stay legacy::Color\n", "spell_s legacy")]
    {
        let s = one(tag, &[("a.cpp", local)], None, policy);
        check(&s, 2, "Color", proposal);
    }
    let s = one("ue-dep", &[("dep/d.h", dep), ("a.cpp", main)], Some("dep"), "");
    check(&s, 2, "Color", "spell_s legacy");
    check(&s, 3, "legacy::Plain", "keep");
    check(&s, 4, "Color", "spell_s legacy");
}

/// 253r3 §5 (proof `p7`): a template and a class defined at file scope as
/// `legacy::tf` and `legacy::C`: θ is their declaration's side, `M`, and the
/// qualified names reroot (clang 19: same value).
#[test]
fn rq_found_side_template_and_class_at_file_scope() {
    let p7 = "namespace legacy { template <class T> T tf(T); struct C; }\ntemplate <class T> T legacy::tf(T t) { return t; }\nstruct legacy::C { int k = 2; };\nint u() { legacy::C c; return legacy::tf(c.k); }\nint main() { return u(); }\n";
    let s = one("rq-p7", &[("a.cpp", p7)], None, "");
    let d = dump(&s);
    assert_eq!(got(&s, 4, "legacy::C"), "reroot", "{d}");
    assert_eq!(got(&s, 4, "legacy::tf"), "reroot", "{d}");
}

/// 253r3 §5 "The placement check stays" (proof `p6`; MF-P1's permanent parsed
/// case; mutant P1): the enumerators of `enum legacy::E : int { A = 3 };`
/// written at file scope are not redeclarable, so θ is their π, `Out`, while
/// `legacy` holds them: `legacy::A` is `unseen (placement)` (clang 19: `keep`
/// ill-formed).
#[test]
fn rq_placement_enumerator_of_file_scope_enum_is_unseen() {
    let p6 = "namespace legacy { enum E : int; }\nenum legacy::E : int { A = 3 };\nint u() { return legacy::A; }\nint main() { return u(); }\n";
    let s = one("rq-p6", &[("a.cpp", p6)], None, "");
    let d = dump(&s);
    assert_eq!(got(&s, 3, "legacy::A"), "unseen (placement)", "{d}");
    assert_eq!(s.counters["m4.rq.unseen.placement"], 1, "{d}");
}

/// 253r3 §5 "Where θ is read" (the contest's found sides, `mod.rs`): a shared
/// header's `f()` is found as the header declaration in `a.cpp` and as the
/// file-scope definition `int legacy::f() {}` in `b.cpp`. Both are one entity
/// on one side (θ), so both observers keep and nothing is contested.
#[test]
fn rq_contest_file_scope_definition_is_one_side() {
    let files = [
        ("f.h", "#pragma once\nnamespace legacy { int f(); }\n"),
        ("use.h", "#pragma once\nnamespace legacy { inline int t() { return f(); } }\n"),
        ("a.cpp", "#include \"f.h\"\n#include \"use.h\"\nint a() { return legacy::t(); }\n"),
        (
            "b.cpp",
            "#include \"f.h\"\nint legacy::f() { return 1; }\n#include \"use.h\"\nint b() { return legacy::t(); }\n",
        ),
    ];
    let seen = many("rq-contest-theta", &files, None, "", &["a.cpp", "b.cpp"]);
    let d = dumps(&seen);
    for s in &seen {
        let f = s.rows.iter().find(|r| r.file == "use.h" && r.text == "f").expect("use.h `f`");
        assert_eq!(f.proposal_text, "keep", "{d}");
    }
    let t = tally(&seen);
    assert_eq!(t.contested(), 0, "{t:?}\n{d}");
}

use common::case_scratch;

// ---------------------------------------------------------------------------
// WP-249 (195-K K2): the requalifier's claims.

/// [`one`] with the claims of the anchors `decline` names (`<line>:<text>`) declined
/// by hand (`write_claims_declining`, FU-1).
fn one_declining(
    name: &str,
    files: &[(&str, &str)],
    readonly: Option<&str>,
    policy: &str,
    decline: &[&str],
) -> Seen {
    let main = files[files.len() - 1].0;
    run(&Case {
        name,
        files,
        readonly,
        policy,
        mains: &[main],
        patch_a: None,
        from: "legacy",
        plants: &[],
        wraps: Wraps::Wired,
        whole: false,
        decline,
    })
    .pop()
    .unwrap()
}

/// WP-448 and `spec/migrate.md` §11.4. An operator can use the split
/// projection only if its required nomination actually has a replacement
/// claim. Withdraw that claim after Kiln gives its answer, as a conflicting
/// landing can do, and require the planner to regenerate without it.
#[test]
fn wp448_a_declined_nomination_withdraws_the_retained_declarator_receipt() {
    let dep = "namespace legacy {
int anchor();
namespace detail { struct Big { int v; Big operator+(long) const; }; }
}
";
    let source = "#include \"dep/keep.h\"
namespace legacy { int owned_fn() { return 1; } namespace detail { int moving() { return 2; } } }
using namespace legacy;
using namespace detail;
Big detail::Big::operator+(long b) const { return Big{v + int(b)}; }
int user() { return owned_fn() + anchor() + moving() + (Big{1} + 2).v; }
";
    let files = [("dep/keep.h", dep), ("a.cpp", source)];
    let control = one("wp448-nomination-emitted", &files, Some("dep"), "");
    assert_eq!(control.claim("a.cpp", "detail").image, "::legacy::detail");
    assert_eq!(control.claim("a.cpp", "detail::Big").image, "legacy::detail::Big");

    let declined =
        one_declining("wp448-nomination-withdrawn", &files, Some("dep"), "", &["4:detail"]);
    let declarator = declined.claim("a.cpp", "detail::Big");
    assert_ne!(declarator.stance, Stance::Replace, "{declarator:?}\n{}", dump(&declined));
}

/// A refusal claim with `reason` and at least one pin.
fn assert_refused(s: &Seen, file: &str, text: &str, reason: Reason) {
    let c = s.claim(file, text);
    assert_eq!(c.spell.is_empty(), reason != Reason::SpellRejected, "WP-404 code: {c:?}");
    assert_eq!((c.stance, c.reason), (Stance::Refuse, reason), "{c:?}\n{}", dump(s));
    assert!(!c.pins.is_empty(), "a refusal with `pin none`: {c:?}");
}

/// WP-404: the claim over `text` is refused `spell_rejected` for `code` alone.
fn assert_spell(s: &Seen, file: &str, text: &str, code: SpellRejected) {
    let c = s.claim(file, text);
    assert_eq!((c.stance, c.reason), (Stance::Refuse, Reason::SpellRejected), "{c:?}");
    assert_eq!(c.spell, [code.name()], "{text}: {c:?}");
}

/// A refusal claim with `reason` and exactly `pins` (by display name, sorted;
/// empty: `pin none`).
fn assert_refused_pins(s: &Seen, file: &str, text: &str, reason: Reason, pins: &[&str]) {
    let c = s.claim(file, text);
    assert_eq!(c.spell.is_empty(), reason != Reason::SpellRejected, "WP-404 code: {c:?}");
    assert_eq!((c.stance, c.reason), (Stance::Refuse, reason), "{c:?}\n{}", dump(s));
    assert_eq!(c.pins, pins, "{text}: {c:?}\n{}", dump(s));
}

/// The FU-1 `c1` source: a global `a::f` returns 2, the moving `legacy::a::f` 1; a
/// staying `g` holds `using a::f;` and calls `f(1)` (clang 19: before 1; declarator
/// spelled 1; declarator not edited 2, silently).
const FU1_C1: &str = "namespace a { inline int f(int) { return 2; } }\nnamespace legacy { namespace a { inline int f(int) { return 1; } } }\nnamespace legacy { using a::f; inline int g() { return f(1); } }\nint main() { return legacy::g(); }\n";

/// FU-1 `c1` (coordinator's ruling 4, 253r3 §4, item 9): the declarator's claim is
/// written (`a::f` respelled toward `acme::a`) and `f` through its shadow keeps;
/// with the declarator's claim declined, `f` refuses `shadow_declined` in the same
/// round, with pins.
#[test]
fn rq_a_applied_declined_declarator_refuses_silent_shape() {
    let s = one("rq-fu1-c1", &[("a.cpp", FU1_C1)], None, "stay legacy::g\n");
    let d = dump(&s);
    assert_eq!(got(&s, 3, "a::f"), "spell_m legacy::a", "{d}");
    let decl = s.claim("a.cpp", "a::f");
    assert_eq!(decl.stance, Stance::Replace, "{decl:?}");
    assert_eq!(decl.image, "::acme::a::f", "{decl:?}");
    assert_eq!(s.claim("a.cpp", "f").stance, Stance::Keep);

    let s =
        one_declining("rq-fu1-c1d", &[("a.cpp", FU1_C1)], None, "stay legacy::g\n", &["3:a::f"]);
    assert_refused_pins(&s, "a.cpp", "a::f", Reason::SpellRejected, &["legacy::a::f(int)"]);
    assert_spell(&s, "a.cpp", "a::f", SpellRejected::DeclinedByHand);
    assert_refused_pins(&s, "a.cpp", "f", Reason::ShadowDeclined, &["legacy::a::f(int)"]);
}

/// The FU-1 `c1` shape declined by a record, not by hand: `legacy::a` sits in an
/// inline namespace `v1` in the moving code, so the declarator's spelling would
/// have to write past an inline component the name did not write (R4:
/// `inline_view`, always a refusal, WP-249 FR1). The declarator refuses, pinning
/// the declarations on its route (the moving `legacy::v1::a::f`; the holder
/// `using a::f` and `g` stay), and `f` refuses `shadow_declined` with the
/// declarator's pins and its own. Only units are pins (WP-300 fix 3): the namespace
/// `legacy::v1::a` on the route was pinned before, and the fold keys no unit for it.
#[test]
fn rq_a_applied_inline_view_declarator_refuses() {
    let src = "namespace a { inline int f(int) { return 2; } }\nnamespace legacy { inline namespace v1 { namespace a { inline int f(int) { return 1; } } } }\nnamespace legacy { using a::f; inline int g() { return f(1); } }\nint main() { return legacy::g(); }\n";
    let s = one("rq-fu1-c1i", &[("a.cpp", src)], None, "stay legacy::g\n");
    let d = dump(&s);
    let decl = s.claim("a.cpp", "a::f");
    assert_eq!((decl.stance, decl.reason), (Stance::Refuse, Reason::InlineView), "{decl:?}\n{d}");
    assert_eq!(decl.pins, ["legacy::a::f(int)"], "{decl:?}\n{d}");
    let f = s.claim("a.cpp", "f");
    assert_eq!((f.stance, f.reason), (Stance::Refuse, Reason::ShadowDeclined), "{f:?}\n{d}");
    assert_eq!(f.pins, ["legacy::a::f(int)"], "{f:?}\n{d}");
}

/// The FU-1 `w5` source: a moving `using AL::f;` through the staying root alias
/// `legacy::AL = ::x` (a global `AL` names `::y`). clang 19: spelled 1, unedited 2.
const FU1_W5_DEP: &str = "#pragma once\nnamespace x { inline int v = 1; inline int f(int) { return 1; } struct T { int k = 1; }; }\nnamespace y { inline int v = 2; inline int f(int) { return 2; } struct T { int k = 2; }; }\nnamespace AL = ::y;\nnamespace legacy { namespace AL = ::x; }\n";
const FU1_W5: &str = "#include \"dep/d.h\"\nnamespace legacy { using AL::f; inline int g() { return f(1); } }\nint main() { return legacy::g(); }\n";
/// `w5b`: the same through a staying opening (`g` stays).
const FU1_W5B: &str = "namespace x { inline int f(int) { return 1; } }\nnamespace y { inline int f(int) { return 2; } }\nnamespace AM = ::y;\nnamespace legacy { namespace AM = ::x; }\nnamespace legacy { using AM::f; inline int g() { return f(1); } }\nint main() { return legacy::g(); }\n";

/// FU-1 `w5` / `w5b` (ruling 4): the alias declarator is spelled `spell_out x`, `f`
/// keeps; declined, `f` refuses `shadow_declined`.
#[test]
fn rq_a_applied_declined_alias_declarator_refuses() {
    let files = [("dep/d.h", FU1_W5_DEP), ("a.cpp", FU1_W5)];
    let s = one("rq-fu1-w5", &files, Some("dep"), "");
    assert_eq!(got(&s, 2, "AL::f"), "spell_out x", "{}", dump(&s));
    assert_eq!(s.claim("a.cpp", "AL::f").stance, Stance::Replace);
    assert_eq!(s.claim("a.cpp", "f").stance, Stance::Keep);
    let s = one_declining("rq-fu1-w5d", &files, Some("dep"), "", &["2:AL::f"]);
    assert_refused_pins(&s, "a.cpp", "AL::f", Reason::SpellRejected, &["legacy::f"]);
    assert_spell(&s, "a.cpp", "AL::f", SpellRejected::DeclinedByHand);
    assert_refused_pins(&s, "a.cpp", "f", Reason::ShadowDeclined, &["legacy::f", "legacy::g()"]);

    let files = [("a.cpp", FU1_W5B)];
    let s = one("rq-fu1-w5b", &files, None, "stay legacy::g\n");
    assert_eq!(got(&s, 5, "AM::f"), "spell_out x", "{}", dump(&s));
    assert_eq!(s.claim("a.cpp", "AM::f").stance, Stance::Replace);
    assert_eq!(s.claim("a.cpp", "f").stance, Stance::Keep);
    let s = one_declining("rq-fu1-w5bd", &files, None, "stay legacy::g\n", &["5:AM::f"]);
    assert_refused_pins(&s, "a.cpp", "AM::f", Reason::SpellRejected, &["legacy::AM"]);
    assert_spell(&s, "a.cpp", "AM::f", SpellRejected::DeclinedByHand);
    assert_refused_pins(&s, "a.cpp", "f", Reason::ShadowDeclined, &["legacy::AM"]);
}

/// `s3` beside FU-1 (ruling 4): the rerooted declarators are replaced, `T` and `f`
/// keep; declined, `T` refuses (its image would be ill-formed, not silent).
#[test]
fn rq_a_applied_s3_declarators() {
    let s = one("rq-fu1-s3", &[("a.cpp", S3)], None, "");
    assert_eq!(s.claim("a.cpp", "legacy::a::T").stance, Stance::Replace);
    assert_eq!(s.claim("a.cpp", "legacy::a::T").image, "acme::a::T");
    assert_eq!(s.claim("a.cpp", "T").stance, Stance::Keep);
    assert_eq!(s.claim("a.cpp", "f").stance, Stance::Keep);
    let s = one_declining("rq-fu1-s3d", &[("a.cpp", S3)], None, "", &["2:legacy::a::T"]);
    assert_refused(&s, "a.cpp", "legacy::a::T", Reason::SpellRejected);
    assert_spell(&s, "a.cpp", "legacy::a::T", SpellRejected::DeclinedByHand);
    assert_refused(&s, "a.cpp", "T", Reason::ShadowDeclined);
    assert_eq!(s.claim("a.cpp", "f").stance, Stance::Keep);
}

/// Whether `s` has a refusal claim over `text` in `file`.
fn refuses_at(s: &Seen, file: &str, text: &str) -> bool {
    s.claims().iter().any(|c| c.file == file && c.text == text && c.stance == Stance::Refuse)
}

/// 195-Ka §4 X arm, rooted (`mb1`), now the fallback path of tier 2 (design
/// macro-sites §6 B1): `::legacy::target` written by a read-only header's macro
/// body in a moving opening, `target` moving: P0 reroots; the body's bytes cannot
/// be edited, so the name is refused `macro_body` at the invocation, pinning only
/// the found declaration's unit (never the holder, `use`). The owned twin is a
/// tier-2 `replace` (`rq_t2_owned_rooted_body_is_replaced`).
#[test]
fn rq_t2_macro_body_rooted_refusal_pins_found_only() {
    let dep = "#pragma once\n#define CALL_T() ::legacy::target()\n";
    let a = "#include \"dep/m.h\"\nnamespace legacy { inline int target() { return 1; } }\nnamespace legacy { inline int use() { return CALL_T(); } }\nint main() { return legacy::use() - 1; }\n";
    let s = one("rq-x-rooted", &[("dep/m.h", dep), ("a.cpp", a)], Some("dep"), "");
    let d = dump(&s);
    let c = s.claim("a.cpp", "CALL_T");
    assert_eq!((c.stance, c.reason), (Stance::Refuse, Reason::MacroBody), "{c:?}\n{d}");
    assert!(c.pins.iter().any(|p| p.contains("target")), "{c:?}");
    assert!(!c.pins.iter().any(|p| p.contains("use")), "the holder is pinned: {c:?}");
}

/// The owned twin of `rq_t2_macro_body_rooted_refusal_pins_found_only`: the
/// replacement list is tier-2 text, one rung-3 `replace` of it, tier bit 2.
#[test]
fn rq_t2_owned_rooted_body_is_replaced() {
    let a = "#define CALL_T() ::legacy::target()\nnamespace legacy { inline int target() { return 1; } }\nnamespace legacy { inline int use() { return CALL_T(); } }\nint main() { return legacy::use() - 1; }\n";
    let s = one("rq-t2-rooted", &[("a.cpp", a)], None, "");
    let d = dump(&s);
    let c = s.claim("a.cpp", "::legacy::target");
    assert_eq!(
        (c.stance, c.image.as_str(), c.tiers),
        (Stance::Replace, "::acme::target", 4),
        "{c:?}\n{d}"
    );
    assert!(!refuses_at(&s, "a.cpp", "CALL_T"), "{d}");
}

/// A tier-2 refusal of a name rooted as written (an expansion stringizes it
/// alone: `stringized_only`) pins the found declaration's unit, never the
/// holder's (195-Ka §4, `mb1`, read by every landing).
#[test]
fn rq_t2_rooted_body_refusal_pins_found_only() {
    let a = "#define STR(x) #x\n#define XSTR(x) STR(x)\n#define T_NAME ::legacy::target\nnamespace legacy { inline int target() { return 1; } }\nnamespace legacy { inline int use() { return T_NAME() + (XSTR(T_NAME)[0] == ':' ? 0 : 1); } }\nint main() { return legacy::use() - 1; }\n";
    let s = one("rq-t2-rooted-pins", &[("a.cpp", a)], None, "");
    let d = dump(&s);
    let c = s.claim("a.cpp", "::legacy::target");
    assert_eq!((c.stance, c.reason, c.tiers), (Stance::Refuse, Reason::MacroBody, 4), "{c:?}\n{d}");
    assert!(c.pins.iter().any(|p| p.contains("target")), "{c:?}");
    assert!(!c.pins.iter().any(|p| p.contains("use")), "the holder is pinned: {c:?}");
}

/// 195-Ka §4 X arm, relative: `target()` written by a macro body in a moving `use`,
/// the found `target` a read-only dependency's (staying): P0 spells, refused
/// `macro_body` at the invocation, pinning the holder `use` (the found unit is no
/// mover). The rooted mutant (`rooted` read as true) pins nothing here.
#[test]
fn rq_x_macro_body_relative_pins_holder_and_found() {
    let dep = "#pragma once\nnamespace legacy { inline int target() { return 1; } }\n";
    let a = "#include \"dep/d.h\"\n#define CALL_T() target()\nnamespace legacy { inline int use() { return CALL_T(); } }\nint main() { return legacy::use() - 1; }\n";
    let s = one("rq-x-rel", &[("dep/d.h", dep), ("a.cpp", a)], Some("dep"), "");
    let d = dump(&s);
    if !refuses_at(&s, "a.cpp", "CALL_T") {
        // The fold holds `use` (it names a read-only declaration of the old root):
        // P0 keeps, and the body stays right.
        assert!(
            s.claims().iter().all(|c| c.stance != Stance::Replace || c.text != "legacy"),
            "{d}"
        );
        return;
    }
    let c = s.claim("a.cpp", "CALL_T");
    assert_eq!((c.stance, c.reason), (Stance::Refuse, Reason::MacroBody), "{c:?}\n{d}");
    assert!(c.pins.iter().any(|p| p.contains("use")), "{c:?}");
}

/// 195-Ka §4: a rooted macro-body name whose found declaration stays keeps its
/// binding unedited (P0 `keep`): no refusal at the invocation.
#[test]
fn rq_x_macro_body_keeps_when_found_stays() {
    let a = "#define CALL_T() ::legacy::target()\nnamespace legacy { inline int target() { return 1; } }\nnamespace legacy { inline int use() { return CALL_T(); } }\nint main() { return legacy::use() - 1; }\n";
    let s = one("rq-x-keep", &[("a.cpp", a)], None, "stay legacy::target\n");
    assert!(!refuses_at(&s, "a.cpp", "CALL_T"), "{:#?}\n{}", s.claims(), dump(&s));
}

/// 195-Ka §4: a macro invoked outside the root whose body names a mover
/// (`legacy::target()` from `main`). Since WP-373 its replacement list is
/// tier-2 text: the body is written rooted (`::acme::target`), tier bit 2; a
/// read-only header's macro is still refused `macro_body` at the invocation.
#[test]
fn rq_x_macro_invoked_outside_root() {
    let a = "#define CALL_T() legacy::target()\nnamespace legacy { inline int target() { return 1; } }\nint main() { return CALL_T() - 1; }\n";
    let s = one("rq-x-out", &[("a.cpp", a)], None, "");
    let c = s.claim("a.cpp", "legacy::target");
    assert_eq!(
        (c.stance, c.image.as_str(), c.tiers),
        (Stance::Replace, "::acme::target", 4),
        "{c:?}\n{}",
        dump(&s)
    );
    let dep = "#pragma once\n#define CALL_T() legacy::target()\n";
    let a =
        format!("#include \"dep/m.h\"\n{}", a.replace("#define CALL_T() legacy::target()\n", ""));
    let s = one("rq-x-out-ro", &[("dep/m.h", dep), ("a.cpp", &a)], Some("dep"), "");
    let c = s.claim("a.cpp", "CALL_T");
    assert_eq!((c.stance, c.reason), (Stance::Refuse, Reason::MacroBody), "{c:?}\n{}", dump(&s));
    assert!(c.pins.iter().any(|p| p.contains("target")), "{c:?}");
}

/// 195-Ka `mb2`: one body token, two expansions wanting two spellings (`MK(S)` with
/// `S` staying keeps; `MK(M)` with `M` moving would need `acme`). Since WP-387 the
/// body's `legacy::` is a head site (H1 (b), macro-viability §3.1): its two landings
/// disagree, so it is refused `macro_body`, cause `family_split`, pinned by the
/// moving anchor's found declaration alone (H3), never an edit of the body.
#[test]
fn rq_x_two_expansions_disagree() {
    let a = "#define MK(T) legacy::T\nnamespace legacy { struct S {}; }\nnamespace legacy { struct M {}; }\nMK(S) s; MK(M) m;\nint main() {}\n";
    let s = one("rq-x-mb2", &[("a.cpp", a)], None, "stay legacy::S\n");
    let heads: Vec<&ClaimView> = s.claims().iter().filter(|c| c.tiers == 4).collect();
    assert_eq!(heads.len(), 1, "{:#?}", s.claims());
    let c = heads[0];
    assert_eq!(
        (c.text.as_str(), c.stance, c.reason),
        ("legacy", Stance::Refuse, Reason::MacroBody),
        "{c:?}"
    );
    assert_eq!((c.votes, c.pins.as_slice()), (2, ["legacy::M".to_owned()].as_slice()), "{c:?}");
    assert!(c.notes.iter().any(|n| n == "cause family_split"), "{c:?}");
    assert!(s.claims().iter().all(|c| c.text != "MK"), "{:#?}", s.claims());
}

/// WP-254 review SF2: `gen/req.inc` (read-only) names the owned mover `target`
/// (`legacy::target()`) at TU scope. The row is class X, and the requalifier makes no
/// claim there: `target` moves and nothing refuses the unit (clang 19 rejects that image:
/// `use of undeclared identifier 'legacy'`). The survey lists such a name in its section
/// `closure`, and `slip verify` refuses the image.
#[test]
fn rq_x_generated_reference_gets_no_claim() {
    let files = [
        ("api.h", "#pragma once\nnamespace legacy { inline int target() { return 1; } }\n"),
        ("gen/req.inc", "inline int call_target() { return legacy::target(); }\n"),
        (
            "a.cpp",
            "#include \"api.h\"\n#include \"gen/req.inc\"\nint main() { return call_target() - 1; }\n",
        ),
    ];
    let s = run(&Case {
        name: "rq-x-generated",
        files: &files,
        readonly: Some("gen"),
        policy: "",
        mains: &["a.cpp"],
        patch_a: None,
        from: "legacy",
        plants: &[],
        wraps: Wraps::Wired,
        whole: false,
        decline: &[],
    })
    .pop()
    .unwrap();
    let d = dump(&s);
    let rows: Vec<&RowView> = s.rows.iter().filter(|r| r.file == "req.inc").collect();
    assert!(rows.iter().any(|r| r.class == RowClass::X), "{d}");
    assert!(s.claims().iter().all(|c| c.file != "req.inc"), "{:#?}\n{d}", s.claims());
    assert!(s.claims().iter().all(|c| c.stance != Stance::Refuse), "{:#?}\n{d}", s.claims());
}

/// WP-248 re-check c: Kiln records no row at a root opening's own name token
/// (`namespace legacy::inner {`, and `namespace outer::legacy {` with rule
/// `outer::legacy`), so no K2 claim can meet the plan's rename.
#[test]
fn rq_no_row_at_root_token() {
    let s = case(
        "rq-roottok",
        &[(
            "a.cpp",
            "namespace legacy::inner {\ninline int f() { return 1; }\n}\nnamespace legacy { inline int g() { return inner::f(); } }\nint u() { return legacy::inner::f() + legacy::g(); }\n",
        )],
        "legacy",
        &[],
    );
    assert!(s.rows.iter().all(|r| r.line != 1), "{}", dump(&s));
    assert!(s.claims().iter().all(|c| !c.text.contains("inner {")), "{:#?}", s.claims());
    let s = case(
        "rq-roottok2",
        &[(
            "a.cpp",
            "namespace outer::legacy {\ninline int f() { return 1; }\n}\nint u() { return outer::legacy::f(); }\n",
        )],
        "outer::legacy",
        &[],
    );
    assert_eq!(s.side("outer::legacy::f()", 2), Side::M, "{}", dump(&s));
    assert!(s.rows.iter().all(|r| r.line != 1), "{}", dump(&s));
    let c = s.claim("a.cpp", "outer::legacy::f");
    assert_eq!(c.stance, Stance::Replace, "{c:?}");
}

/// WP-248 re-check e N4: in a template, `using legacy::swap; swap(a, b);` is L (the
/// found set holds a block-scope using-shadow), not A: K2 writes nothing there.
#[test]
fn rq_row_class_l_block_using_dependent() {
    let a = "namespace legacy { template <class T> void swap(T &, T &) {} }\ntemplate <class T> void sw(T &a, T &b) { using legacy::swap; swap(a, b); }\nint main() { int x = 1, y = 2; sw(x, y); return 0; }\n";
    let s = one("rq-n4", &[("a.cpp", a)], None, "");
    let d = dump(&s);
    let rows: Vec<&RowView> = s.rows.iter().filter(|r| r.line == 2 && r.text == "swap").collect();
    assert!(!rows.is_empty(), "{d}");
    for r in rows {
        assert_eq!(r.class, RowClass::L, "{r:?}\n{d}");
    }
    assert!(s.claims().iter().all(|c| c.text != "swap"), "{:#?}", s.claims());
}

/// R4 through an inline root (WP-249, `sf-d2`): the root `outer::legacy` is
/// inline through a read-only dependency (`namespace outer::inline legacy {}`)
/// and `u` names `outer::f` past it. P0 proposes `spell_s` toward
/// `outer::legacy`, and the spelling would write past the inline root the name
/// did not write: `refuse(inline_view)`, always (WP-249 FR1, MF-1: the keep that
/// read the sides is gone; whether `outer::f` still names the same set is lookup,
/// Kiln KR-5). Pins: the route's declarations and the holder (`u` is outside the
/// root): the moving `f`, and `pin none` once `f` stays (no convergence until
/// KR-5; the unqualified shapes are `relocate_refusals`' `sf_c1`, `ha1`,
/// `wa_i1`). The control: an inline component the name wrote is spelled.
#[test]
fn rq_r4_inline_root_the_name_passes_refuses() {
    let dep = "#pragma once\nnamespace outer::inline legacy {}\n";
    let a = "#include \"dep/legacy.h\"\nnamespace outer::legacy {\ninline int f() { return 1; }\n}\ninline int u() { return outer::f(); }\n";
    let probe = |name: &str, policy: &str| {
        run(&Case {
            name,
            files: &[("dep/legacy.h", dep), ("a.cpp", a)],
            readonly: Some("dep"),
            policy,
            mains: &["a.cpp"],
            patch_a: None,
            from: "outer::legacy",
            plants: &[],
            wraps: Wraps::Wired,
            whole: false,
            decline: &[],
        })
        .pop()
        .unwrap()
    };
    for (name, policy, pins) in [
        ("rq-r4-inline-root", "", &["outer::f()"][..]),
        ("rq-r4-inline-root-stay", "stay outer::f()\n", &[][..]),
    ] {
        let s = probe(name, policy);
        assert_refused_pins(&s, "a.cpp", "outer::f", Reason::InlineView, pins);
    }
    // The name writes the inline component: nothing passes it. Its leader `v1` is
    // below the root, so rung 1 writes the absolute form.
    let a2 = "namespace legacy { inline namespace v1 { inline int f() { return 1; } } }\nnamespace legacy { inline int g() { return v1::f(); } }\nint main() { return legacy::g() - 1; }\n";
    let s = one("rq-r4-inline-written", &[("a.cpp", a2)], None, "stay legacy::g\n");
    let c = s.claim("a.cpp", "v1::f");
    assert_eq!((c.stance, c.image.as_str()), (Stance::Replace, "::acme::v1::f"), "{:#?}", s.claims);
}

/// WP-249 FR1, MF-1 repro A (review `zz249_r4_alias_moves`): `g` stays and writes
/// `AL::f()` through the alias `legacy::AL = ::other`, which moves with the root;
/// the found `other::v1::f` is in an inline namespace the name did not write. The
/// keep this used to give bound `::third::f` once `legacy::AL` moved (clang 19: exit
/// 0 → 1). Now `refuse(inline_view)`, pinning the route's declarations and the
/// holder: the moving alias alone. Control (no `inline`): spelled `::other::f`.
const R4_ALIAS: &str = "namespace other { inline namespace v1 { inline int f() { return 1; } } }\nnamespace third { inline int f() { return 2; } }\nnamespace AL = ::third;\nnamespace legacy { namespace AL = ::other; }\nnamespace legacy { inline int g() { return AL::f(); } }\nint main() { return legacy::g() - 1; }\n";

/// MF-1 repro B (review `zz249_r4_directive_abs_moves`): `g` stays and finds
/// `legacy::p::v1::f` (staying, inline `v1`) through `using namespace ::legacy::p;`
/// in an opening that moves. The keep bound the global `f` (exit 0 → 1). Then
/// `refuse(inline_view)`, pinning `legacy` and `legacy::p`: namespaces, which no
/// cure can stay (the basis keeps the directive; it is no mover). WP-300 fix 3:
/// only units are pins, so this refusal has none, and it is the named map error
/// `route_pins_empty`, never a silent `pin none`. Control: `::legacy::p::f`.
const R4_DIRECTIVE: &str = "namespace legacy { namespace p { inline namespace v1 { inline int f() { return 1; } } } }\ninline int f() { return 2; }\nnamespace legacy { using namespace ::legacy::p; }\nnamespace legacy { inline int g() { return f(); } }\nint main() { return legacy::g() - 1; }\n";

#[test]
fn rq_r4_route_moves_refuses_inline_view() {
    let s = one("rq-r4-alias", &[("a.cpp", R4_ALIAS)], None, "stay legacy::g\n");
    assert_refused_pins(&s, "a.cpp", "AL::f", Reason::InlineView, &["legacy::AL"]);
    let control = R4_ALIAS.replace(
        "inline namespace v1 { inline int f() { return 1; } }",
        "inline int f() { return 1; }",
    );
    let s = one("rq-r4-alias-c", &[("a.cpp", &control)], None, "stay legacy::g\n");
    let c = s.claim("a.cpp", "AL::f");
    assert_eq!(
        (c.stance, c.image.as_str()),
        (Stance::Replace, "::other::f"),
        "{c:?}\n{}",
        dump(&s)
    );

    let policy = "stay legacy::g\nstay legacy::p::v1::f\n";
    let s = one("rq-r4-dir", &[("a.cpp", R4_DIRECTIVE)], None, policy);
    let err = s.claims.as_ref().expect_err("route_pins_empty");
    assert!(
        err.starts_with("requalify: route_pins_empty: a `inline_view` refusal at ")
            && err.ends_with(" finds only namespaces to pin"),
        "{err}"
    );
    let control = R4_DIRECTIVE.replace(
        "inline namespace v1 { inline int f() { return 1; } }",
        "inline int f() { return 1; }",
    );
    let s = one("rq-r4-dir-c", &[("a.cpp", &control)], None, "stay legacy::g\nstay legacy::p::f\n");
    let c = s.claim("a.cpp", "f");
    assert_eq!(
        (c.stance, c.image.as_str()),
        (Stance::Replace, "::legacy::p::f"),
        "{c:?}\n{}",
        dump(&s)
    );
}

/// WP-249 FR1, SF-1 (review `zz_review_249_fixed_point_two_steps`): A-applied's
/// fixed point past its first step. The declarator `a::f` (line 3) is declined; the
/// declarator `legacy::f` (line 4, in `z`) found `f` through its shadow and refuses
/// `shadow_declined` (step 1); `z::f` (line 5), found through the second
/// declarator's shadow, refuses in turn (step 2). Mutant `fp1` (no step 2) fails.
const FP_CHAIN: &str = "namespace a { inline int f(int) { return 2; } }\nnamespace legacy { namespace a { inline int f(int) { return 1; } } }\nnamespace legacy { using a::f; inline int g() { return f(1); } }\nnamespace z { using legacy::f; }\nint main() { return z::f(1); }\n";

/// The chain declared in the reverse row order: a use through the second
/// declarator (`z::f` in `u`, line 5) and an unqualified one in `z` (line 6).
const FP_CHAIN_REV: &str = "namespace a { inline int f(int) { return 2; } }\nnamespace legacy { namespace a { inline int f(int) { return 1; } } }\nnamespace legacy { using a::f; inline int g() { return f(1); } }\nnamespace z { using legacy::f; }\ninline int u() { return z::f(1); }\nnamespace z { inline int w() { return f(1); } }\nint main() { return u() + z::w(); }\n";

#[test]
fn rq_a_applied_fixed_point_two_steps() {
    let s =
        one_declining("rq-fp-chain", &[("a.cpp", FP_CHAIN)], None, "stay legacy::g\n", &["3:a::f"]);
    assert_refused(&s, "a.cpp", "a::f", Reason::SpellRejected);
    assert_spell(&s, "a.cpp", "a::f", SpellRejected::DeclinedByHand);
    assert_refused(&s, "a.cpp", "legacy::f", Reason::ShadowDeclined);
    assert_refused(&s, "a.cpp", "z::f", Reason::ShadowDeclined);
    let s = one_declining(
        "rq-fp-chain-rev",
        &[("a.cpp", FP_CHAIN_REV)],
        None,
        "stay legacy::g\n",
        &["3:a::f"],
    );
    assert_refused(&s, "a.cpp", "legacy::f", Reason::ShadowDeclined);
    assert_refused(&s, "a.cpp", "z::f", Reason::ShadowDeclined);
    let in_w: Vec<&ClaimView> =
        s.claims().iter().filter(|c| c.text == "f" && c.stance == Stance::Refuse).collect();
    assert!(
        in_w.iter().any(|c| c.reason == Reason::ShadowDeclined && !c.pins.is_empty()),
        "{:#?}\n{}",
        s.claims(),
        dump(&s)
    );
}

/// SF-1 (review `zz_review_249_fixed_point_cycle`): a cycle of using-declarations
/// in staying code (`using a::f;` in `b`, `using b::f;` in `a`), the declarator of
/// `legacy::p::f` declined: the fixed point terminates, and every claim over
/// `a::f` and `b::f` refuses `shadow_declined` with pins.
const FP_CYCLE: &str = "namespace legacy { namespace p { inline int f(int) { return 1; } } }\nnamespace a { inline int f(long) { return 3; } }\nnamespace b { inline int f(char) { return 4; } }\nnamespace a { using legacy::p::f; }\nnamespace b { using a::f; }\nnamespace a { using b::f; }\nint main() { return a::f(1) + b::f(1) - 2; }\n";

#[test]
fn rq_a_applied_fixed_point_cycle_terminates() {
    let s = one_declining("rq-fp-cycle", &[("a.cpp", FP_CYCLE)], None, "", &["4:legacy::p::f"]);
    assert_refused(&s, "a.cpp", "legacy::p::f", Reason::SpellRejected);
    assert_spell(&s, "a.cpp", "legacy::p::f", SpellRejected::DeclinedByHand);
    for text in ["a::f", "b::f"] {
        let got: Vec<&ClaimView> = s.claims().iter().filter(|c| c.text == text).collect();
        assert_eq!(got.len(), 2, "{text}: {got:#?}\n{}", dump(&s));
        assert!(
            got.iter().all(|c| c.stance == Stance::Refuse
                && c.reason == Reason::ShadowDeclined
                && !c.pins.is_empty()),
            "{text}: {got:#?}"
        );
    }
}

/// WP-249 FR1, SF-2 (review `zz_review_249_view_split_claim`): `ViewSplit` fires
/// for a dependent set (Kiln's found set of `(f)(x)` in a template holds
/// `legacy::a::f` and `legacy::b::f`, no one namespace holds both): the claim is
/// `refuse(view_split)` with pins. A non-dependent call has Kiln's selected
/// overload instead and is spelled (`relocate_render`'s
/// `rq_v_two_directive_views_call_selects_one*`). Mutant `vskeep` (`ViewSplit` →
/// keep) fails here. The directives are in a macro body (WP-305: kept, walked
/// as written).
#[test]
fn rq_view_split_claim_refuses_dependent_set() {
    let text = "namespace legacy::a { inline int f(int) { return 1; } }\nnamespace legacy::b { inline int f(long) { return 2; } }\n#define UAB using namespace legacy::a; using namespace legacy::b;\nUAB\ntemplate <class T> int w(T x) { return (f)(x); }\nint u() { return w(1); }\n";
    let s = one("rq-view-split-claim", &[("a.cpp", text)], None, "");
    assert_refused_pins(
        &s,
        "a.cpp",
        "f",
        Reason::ViewSplit,
        &["legacy::a::f(int)", "legacy::b::f(long)"],
    );
}

/// WP-249 FR1 (review N): a comment inside a respelled qualified name. Kiln records
/// each component's token, not the `::` between them nor the comment, and answers
/// what else is there when it is asked (ledger row 110): a name whose text between
/// its tokens is more than `::` and white space is `refuse(comment_in_name)`, never
/// respelled without the comment. Pins: the found `f` (it moves; the holder `main`
/// is outside the root). White space alone is respelled (WP-904,
/// `rq_white_space_in_a_name_stays_where_it_was_written`).
#[test]
fn rq_comment_in_name_refuses() {
    let src = |name: &str| {
        format!(
            "namespace legacy {{ namespace a {{ inline int f() {{ return 1; }} }} }}\nint main() {{ return {name}() - 1; }}\n"
        )
    };
    for (tag, name) in [
        ("rq-cin-after", "legacy::/*c*/a::f"),
        ("rq-cin-before", "legacy /*c*/ :: a::f"),
        ("rq-cin-line", "legacy:: // c\n a::f"),
        ("rq-cin-global", "::/*c*/legacy::a::f"),
    ] {
        let s = one(tag, &[("a.cpp", &src(name))], None, "");
        assert_refused_pins(&s, "a.cpp", name, Reason::CommentInName, &["legacy::a::f()"]);
    }
    // WP-904: a line splice, alone and beside white space, and a comment in one
    // gap where another gap has a line break.
    for (tag, name) in [
        ("rq-cin-splice", "legacy::\\\n a::f"),
        ("rq-cin-splice-blank", "legacy::a \\\n ::f"),
        ("rq-cin-mixed", "legacy::\n a::/*c*/f"),
        ("rq-cin-mixed-back", "legacy::/*c*/a::\n f"),
    ] {
        let s = one(tag, &[("a.cpp", &src(name))], None, "");
        assert_refused_pins(&s, "a.cpp", name, Reason::CommentInName, &["legacy::a::f()"]);
    }
    // N1, a known over-refusal: the `template` keyword sits in the gap before
    // the last component (Kiln's `Other`), so a name is refused that a
    // respelling could keep (`acme::a::template f<int>`).
    let tsrc = "namespace legacy { namespace a { template <class T = int> inline int f() { return 1; } } }\nint main() { return legacy::a::template f<int>() - 1; }\n";
    let s = one("rq-cin-template", &[("a.cpp", tsrc)], None, "");
    assert_refused_pins(
        &s,
        "a.cpp",
        "legacy::a::template f",
        Reason::CommentInName,
        &["legacy::a::f"],
    );
}

/// WP-904 and WP-929 (`spec/landed/migrate/WP-904.md`): white space beside a `::` of a
/// name, as Kiln's `qualified_name_gaps` answers it, is copied to the same side of the
/// same `::` of the replacement.
#[test]
fn rq_white_space_in_a_name_stays_where_it_was_written() {
    for (tag, name, image) in [
        ("rq-ws-blank", "legacy :: a::f", "acme :: a::f"),
        ("rq-ws-break", "legacy::\n  a::f", "acme::\n  a::f"),
        ("rq-ws-vtab", "legacy\x0b::a::f", "acme\x0b::a::f"),
        ("rq-ws-ff", "legacy\x0c::a::f", "acme\x0c::a::f"),
        ("rq-ws-each", "legacy\n::\ta \n ::  f", "acme\n::\ta \n ::  f"),
        ("rq-ws-global", "::\nlegacy::a:: f", "::\nacme::a:: f"),
    ] {
        let text = format!(
            "namespace legacy {{ namespace a {{ inline int f() {{ return 1; }} }} }}\nint main() {{ return {name}() - 1; }}\n"
        );
        let s = one(tag, &[("a.cpp", &text)], None, "");
        let c = s.claim("a.cpp", name);
        assert_eq!((c.stance, c.image.as_str()), (Stance::Replace, image), "{c:?}\n{}", dump(&s));
    }
}

/// K3 case (WP-249 oracle, `render_sfh1_*`): Kiln WP-4290 supplies the
/// anonymous-record step for both spellings. The qualified class L row
/// proposes a reroot and has no claim site.
#[test]
fn rq_k3_anonymous_union_route_has_no_claim_site() {
    let a = "namespace legacy {\nstatic union { int au; };\ninline int ua() { return au; }\n}\nint f() { return legacy::au + legacy::ua(); }\n";
    let s = one("rq-k3-anon-union", &[("a.cpp", a)], None, "");
    let rows = dump(&s);
    let qualified = s.row(5, "legacy::au");
    assert_eq!(
        (qualified.class, qualified.proposal, qualified.site),
        (RowClass::L, Proposal::Reroot, false),
        "{rows}"
    );
    let plain = s.row(3, "au");
    assert_eq!(
        (plain.class, plain.proposal, plain.site),
        (RowClass::L, Proposal::Keep, false),
        "{rows}"
    );
    for row in [qualified, plain] {
        assert!(
            row.facts.contains(
                "routes=Complete[\"legacy::(anonymous union)::au@a.cpp:2 steps=anon\"] sel=*"
            ),
            "{rows}"
        );
    }
    assert!(s.claims().iter().all(|c| c.text != "legacy::au" && c.text != "au"), "{rows}");
}

/// Kiln WP-4290 records the anonymous union and nested struct. WP-305
/// retargets the client directive, so its qualified member name holds.
#[test]
fn wp291_namespace_anonymous_record_routes() {
    let cpp = "namespace legacy { static union { struct { int au; }; float bu; }; int read() { return au; } }
namespace client { using namespace legacy; }
namespace outer { namespace { union { int v; float w; }; } }
int a() { return legacy::au; }
int b() { return client::au; }
int c() { return outer::v; }
int d() { union { int local; float x; }; return local; }
";
    let seen = one("wp291-namespace-rows", &[("a.cpp", cpp)], None, "");
    let direct = seen.row(4, "legacy::au");
    assert_eq!(direct.proposal, Proposal::Reroot);
    assert!(direct.facts.contains(" steps=anon>anon\""), "{direct:?}");
    let via = seen.row(5, "client::au");
    assert_eq!((via.class, via.proposal, via.site), (RowClass::L, Proposal::Keep, false));
    assert!(via.facts.contains(" steps=udir>anon>anon\""), "{via:?}");
    let replacements: Vec<_> = seen
        .claims()
        .iter()
        .filter(|claim| claim.stance == Stance::Replace)
        .map(|claim| (claim.text.as_str(), claim.image.as_str()))
        .collect();
    assert_eq!(replacements, [("legacy", "acme"), ("legacy", "acme")]);
    assert_eq!(seen.row(1, "au").proposal, Proposal::Keep);
    let outside = seen.row(6, "outer::v");
    assert_eq!(outside.proposal, Proposal::Keep);
    assert!(outside.facts.contains(" steps=udir>anon\""), "{outside:?}");
    let local = seen.row(7, "local");
    assert_eq!(local.proposal, Proposal::Keep);
    assert!(local.facts.contains("routes=NotInScope[]"), "{local:?}");
}

#[test]
fn wp291_anonymous_record_route_stays_in_read_only_namespace() {
    let header = "namespace legacy { static union { int au; float bu; }; }";
    let cpp = "#include \"h.h\"\nint use() { return legacy::au; }";
    let seen = one("wp291-read-only-route", &[("h.h", header), ("a.cpp", cpp)], Some("h.h"), "");
    let row = seen.row(2, "legacy::au");
    assert_eq!(row.proposal, Proposal::Keep);
    assert!(row.facts.contains(" steps=anon\""), "{row:?}");
}

/// The direct `Member` route belongs to the class, while the independently
/// recorded name inside the decltype operand still goes through P0.
#[test]
fn wp306_type_qualifier_keep_reads_the_member_route() {
    let source = "namespace legacy { struct Flag { static constexpr bool value = true; }; }\n\
                  int f() { return decltype(legacy::Flag{})::value; }\n";
    let seen = one("wp306-type-member", &[("a.cpp", source)], None, "");
    let member = seen.row(2, "decltype(legacy::Flag{})::value");
    assert_eq!(
        (member.class, member.proposal, member.site),
        (RowClass::L, Proposal::Keep, false),
        "{}",
        dump(&seen)
    );
    assert_eq!(got(&seen, 2, "legacy::Flag"), "reroot", "{}", dump(&seen));
}

/// Kiln's typed dependent member lookup is local with no entity yet. The
/// enclosing dependent base puts a competing `value` in the pattern.
#[test]
fn wp306_dependent_specifier_keeps_its_member() {
    let source = "namespace legacy {\n\
                  template<bool B> struct Flag { static constexpr bool value = B; };\n\
                  template<class T> struct Base { static constexpr bool value = false; };\n\
                  template<class T> struct Trait : Base<T> {\n\
                  template<class F> static Flag<true> get(F*);\n\
                  static Flag<false> get(...);\n\
                  static constexpr bool result = decltype(get((T*)nullptr))::value;\n\
                  };\n\
                  }\n";
    let seen = one("wp306-type-pattern", &[("a.cpp", source)], None, "");
    let member = seen.row(7, "decltype(get((T*)nullptr))::value");
    assert!(member.facts.contains("found=- entity=-"), "{}", dump(&seen));
    assert_eq!(
        (member.class, member.proposal, member.unseen, member.site),
        (RowClass::L, Proposal::Keep, None, false),
        "{}",
        dump(&seen)
    );
}

/// The WP-4535 terminal is a qualified redeclaration with a selected route,
/// though it spells an operator rather than an identifier.
#[test]
fn wp306_qualified_operator_route_proposes_reroot() {
    let source = "#pragma once\n\
                  namespace legacy { struct S {}; int operator<<(S,int); }\n\
                  int legacy::operator<<(S,int) { return 0; }\n";
    let seen = one("wp306-operator-reroot", &[("a.cpp", source)], None, "");
    let row = seen.row(3, "legacy::operator<<");
    assert_eq!(
        (row.role, row.class, row.proposal, row.unseen),
        ("redecl", RowClass::D, Proposal::Reroot, None),
        "{}",
        dump(&seen)
    );
}

/// The target of the directive reaches a namespace alias in the same
/// function's semantic namespace. That target's walk also starts there.
#[test]
fn wp306_block_directive_target_reads_function_context() {
    let source = "namespace clocks { using seconds = long; }\n\
                  namespace legacy { namespace timing = clocks; int prune(); }\n\
                  int legacy::prune() {\n\
                    using namespace timing;\n\
                    return seconds(0);\n\
                  }\n";
    let seen = one("wp306-block-directive-target", &[("a.cpp", source)], None, "");
    assert_eq!(got(&seen, 5, "seconds"), "keep", "{}", dump(&seen));
}

// WP-366 (macro-sites design §6 A1): the claims of names written in a macro
// argument, read at the requalifier (`spec/migrate.md` §11.8,
// `spec/landed/migrate/WP-366.md`). The rendered, judged cases are
// `relocate_render`'s `rq_t1_*`.

/// The one claim over `text` in `m.cpp` of a one-observer case.
fn t1_claim(name: &str, src: &str, policy: &str, text: &str) -> ClaimView {
    one(name, &[("m.cpp", src)], None, policy).claim("m.cpp", text).clone()
}

/// §11.8 rule 2: a claim at a tier-1 site has tier bit 1 and votes its landings;
/// a macro on the chain that stringizes the argument puts `stringized <macro>`
/// on it.
#[test]
fn rq_t1_claim_votes_and_notes() {
    let c = t1_claim(
        "rq-t1-votes",
        "#define TWICE(e) ((e) + (e))\nnamespace legacy { inline int f() { return 1; } }\nint main() { return TWICE(legacy::f()) - 2; }\n",
        "",
        "legacy::f",
    );
    assert_eq!(
        (c.stance, c.image.as_str(), c.tiers, c.votes),
        (Stance::Replace, "acme::f", tiers::T1, 2)
    );
    assert!(c.notes.is_empty(), "{c:?}");
    let c = t1_claim(
        "rq-t1-notes",
        "#define SE(e) ((void)#e, (e))\n#define OUTER(e) SE(e)\nnamespace legacy { inline int f() { return 1; } }\nint main() { return OUTER(legacy::f()) - 1; }\n",
        "",
        "legacy::f",
    );
    assert_eq!((c.stance, c.votes), (Stance::Replace, 1));
    assert_eq!(c.notes, ["stringized SE"], "{c:?}");
    // Shape C: six type landings, one claim.
    let c = t1_claim(
        "rq-t1-six",
        "#define T6(t) t a; t b; t c; t d; t e; t g;\nnamespace legacy { struct Y { int v = 0; }; }\nint main() { T6(legacy::Y) return a.v + b.v + c.v + d.v + e.v + g.v; }\n",
        "",
        "legacy::Y",
    );
    assert_eq!((c.stance, c.image.as_str(), c.votes), (Stance::Replace, "acme::Y", 6));
}

/// §11.8 rule 4 (proof `a1`): landings naming two movers refuse
/// `uses_disagree`, pinned by the union of their pins (§11.9).
#[test]
fn rq_t1_claim_two_meanings_pins_union() {
    let c = t1_claim(
        "rq-t1-two-meanings",
        "namespace legacy { inline int v = 1; namespace inner { inline int v = 2; } }\nnamespace other { namespace legacy = ::legacy::inner; }\n#define BOTH(x) inline int f1() { return x; } namespace other { inline int f2() { return x; } }\nBOTH(legacy::v)\nint main() { return f1() * 10 + other::f2() == 12 ? 0 : 1; }\n",
        "",
        "legacy::v",
    );
    assert_eq!((c.stance, c.reason, c.votes), (Stance::Refuse, Reason::UsesDisagree, 2));
    assert_eq!(c.pins, ["legacy::inner::v", "legacy::v"], "{c:?}");
}

/// The causes a site refuses with (design macro-sites §6 A1, A3): a landing's
/// own chain through a `__VA_OPT__` use `crossing`; a declarative name at tier
/// 1 `crossing` (until Kiln's placement certificates inside an invocation,
/// KM-3); and from Kiln's fates (WP-374) a paste edge `pasted`, a copy invoked
/// on rescan `crossing` (`invoked`), a delivered copy that is no row of the
/// name (a declarator, a component of another name) `crossing`
/// (`use_unrecorded`).
#[test]
fn rq_t1_claim_refusal_causes() {
    let cases: &[(&str, &str, &str, Reason, &str)] = &[
        (
            "rq-t1-paste-edge",
            "#define PV(e) ((e) + e##v)\nnamespace legacy { inline int k = 1; inline int kv = 2; }\nint main() { return PV(legacy::k) - 3; }\n",
            "legacy::k",
            Reason::Pasted,
            "cause paste_edge",
        ),
        (
            "rq-t1-invoked",
            "namespace legacy { inline int M(int n) { return n; } }\n#define M(n) (n + 100)\n#define CALL(f) (f(1) + (f)(2))\nnamespace legacy { inline int g() { return CALL(M); } }\nint main() { return legacy::g() - 103; }\n",
            "M",
            Reason::Crossing,
            "cause invoked",
        ),
        (
            "rq-t1-declaring",
            "namespace legacy { inline int v = 1; }\n#define DU(n) (n + [] { [[maybe_unused]] int n = 0; return 0; }())\nnamespace legacy { inline int g() { return DU(v); } }\nint main() { return legacy::g() - 1; }\n",
            "v",
            Reason::Crossing,
            "cause use_unrecorded",
        ),
        (
            "rq-t1-other-name",
            "namespace legacy { inline int f() { return 1; } }\nnamespace other { namespace legacy { inline int f() { return 2; } } }\n#define Q(x) (x() + other::x())\nint main() { return Q(legacy::f) - 3; }\n",
            "legacy::f",
            Reason::Crossing,
            "cause use_unrecorded",
        ),
        (
            "rq-t1-va-opt",
            "#define V(...) (0 __VA_OPT__(+ __VA_ARGS__))\nnamespace legacy { inline int f() { return 1; } }\nint main() { return V(legacy::f()) - 1; }\n",
            "legacy::f",
            Reason::Crossing,
            "cause va_opt",
        ),
        (
            "rq-t1-declarative",
            "namespace legacy { int x(); }\n#define DEF(n) int n() { return 1; }\nDEF(legacy::x)\nint main() { return legacy::x() - 1; }\n",
            "legacy::x",
            Reason::Crossing,
            "cause declarative",
        ),
    ];
    for &(name, src, text, reason, note) in cases {
        // `g` stays, so its `M` or `v` is respelled toward what moves.
        let policy = if text.contains("::") { "" } else { "stay legacy::g\n" };
        let s = one(name, &[("m.cpp", src)], None, policy);
        let c =
            s.claims().iter().find(|c| c.text == text && c.tiers == tiers::T1).unwrap_or_else(
                || panic!("{name}: no tier-1 claim over `{text}`: {:#?}", s.claims()),
            );
        assert_eq!((c.stance, c.reason), (Stance::Refuse, reason), "{name}: {c:?}");
        assert_eq!(c.notes, [note], "{name}: {c:?}");
        assert!(!c.pins.is_empty(), "{name}: {c:?}");
    }
}

/// A3 (proof `a3` interior): a name inside a pasted argument, away from its
/// edges (`TAIL(a + legacy::v)` with `k_##x`), is no paste operand in Kiln's
/// fates (F3): the claim is the `replace`, no cause noted.
#[test]
fn rq_t1_claim_paste_interior_replaced() {
    let c = t1_claim(
        "rq-t1-paste-interior",
        "namespace legacy { inline int v = 1; }\nint k_a = 5;\n#define TAIL(x) (k_##x)\nint a = 0;\nint main() { return TAIL(a + legacy::v) - 6; }\n",
        "",
        "legacy::v",
    );
    assert_eq!(
        (c.stance, c.image.as_str(), c.tiers, c.votes),
        (Stance::Replace, "acme::v", tiers::T1, 1),
        "{c:?}"
    );
    assert!(c.notes.is_empty(), "{c:?}");
}

/// §11.8 rule 1: a class A landing whose P0 alone would spell the name, beside a
/// landing that keeps, keeps the site; it is never rooted.
#[test]
fn rq_t1_claim_adl_landing_keeps() {
    let c = t1_claim(
        "rq-t1-adl",
        "namespace legacy { struct S {}; inline int f(S) { return 2; } }\ninline int f(int) { return 1; }\n#define TWO(fn) (fn(s) + fn(1))\ninline int g() { legacy::S s; return TWO(f); }\nint main() { return g() - 3; }\n",
        "",
        "f",
    );
    assert_eq!((c.stance, c.tiers, c.votes), (Stance::Keep, tiers::T1, 2));
}

/// A tier-1 landing that keeps writes nothing, so its chain and its class
/// refuse nothing: a declarator-id written in an argument (`DECL(dep_anchor)`
/// in `namespace legacy`) whose declaration stays is no refusal (the
/// `migrate_run` five-outcome fixture's `refused_tu.cpp`, round 2).
#[test]
fn rq_t1_claim_keep_landing_is_not_refused() {
    let s = one(
        "rq-t1-keep-declarator",
        &[(
            "m.cpp",
            "#define DECL(n) int n();\nnamespace legacy {\nDECL(dep_anchor)\nint local_mover() { return 3; }\n}\nint legacy::dep_anchor() { return 1; }\nint main() { return legacy::dep_anchor() + legacy::local_mover() - 4; }\n",
        )],
        None,
        "stay legacy::dep_anchor\n",
    );
    let refused: Vec<&ClaimView> =
        s.claims().iter().filter(|c| c.tiers == tiers::T1 && c.stance == Stance::Refuse).collect();
    assert!(refused.is_empty(), "{refused:#?}");
}

/// The written argument `NAME(dep_anchor)` of `names.def`, with two landings
/// (review of WP-366, F1): in `legacy::stays` (kept by P0) through `keep`, a
/// definition of `NAME` (`prelude` before the namespace), and in the moving
/// `legacy::local_mover` through `+ n()`, where P0 spells `legacy::dep_anchor`.
/// They agree only rooted, so rule 3 raises the keeping landing to rung 3: the
/// claim would write through its chain.
fn rq_t1_raised(name: &str, prelude: &str, keep: &str, policy: &str) -> Seen {
    let src = format!(
        "{prelude}namespace legacy {{\nint dep_anchor();\nint dep_anchor_tag = 7;\n#define NAME(n) {keep}\n#include \"names.def\"\n#undef NAME\n}}\nnamespace legacy {{\ninline int local_mover() {{ return 0\n#define NAME(n) + n()\n#include \"names.def\"\n; }}\n}}\nint legacy::dep_anchor() {{ return 1; }}\n"
    );
    one(name, &[("names.def", "NAME(dep_anchor)\n"), ("m.cpp", &src)], None, policy)
}

/// F1: a keep raised by rule 3 is written through, so every copy of the site is
/// checked like an edit's: a paste edge (`n##_tag`, Kiln's fates: `Pasted`)
/// refuses `pasted`, cause `paste_edge` (WP-374; A1 read it as a `##` hop),
/// never `replace ::legacy::dep_anchor` (votes 2), which would make the pasted
/// token `::legacy::dep_anchor_tag` and stop it naming `stays`' parameter. The
/// rendered twin is `relocate_render`'s `rq_t1_raised_keep_paste_refuses_pasted`.
#[test]
fn rq_t1_claim_raised_keep_paste_edge() {
    let s = rq_t1_raised(
        "rq-t1-raised-paste",
        "",
        "inline int stays(int dep_anchor_tag) { return n() + n##_tag; }",
        "stay legacy::dep_anchor\nstay legacy::dep_anchor_tag\nstay legacy::stays\n",
    );
    let c = s.claim("names.def", "dep_anchor");
    assert_eq!(
        (c.stance, c.reason, c.tiers),
        (Stance::Refuse, Reason::Pasted, tiers::T1),
        "{c:?}\n{}",
        dump(&s)
    );
    assert_eq!(c.notes, ["cause paste_edge"], "{c:?}");
    assert!(!c.pins.is_empty(), "{c:?}");
}

/// F1: a raised keep whose chain passes a `__VA_OPT__` use refuses `crossing`,
/// cause `va_opt`.
#[test]
fn rq_t1_claim_raised_keep_va_opt() {
    let s = rq_t1_raised(
        "rq-t1-raised-va-opt",
        "#define V(...) (0 __VA_OPT__(+ __VA_ARGS__))\n",
        "inline int stays(int k) { return V(n()) + k; }",
        "stay legacy::dep_anchor\nstay legacy::stays\n",
    );
    let c = s.claim("names.def", "dep_anchor");
    assert_eq!((c.stance, c.reason), (Stance::Refuse, Reason::Crossing), "{c:?}\n{}", dump(&s));
    assert_eq!(c.notes, ["cause va_opt"], "{c:?}");
}

/// F1: a raised keep of class D (the argument is the declarator-id of a
/// redeclaration, `int n();`) is never written rooted: the text would declare
/// `int ::legacy::dep_anchor();` inside `namespace legacy`. WP-252: a rooted
/// declarator needs Kiln's exact-site proof, and Kiln's in-place query gives
/// none for a declarator in argument text that is no member written at file
/// scope, so this landing has no rooted spelling. Rule 3 finds no text both
/// landings take, and the site refuses `uses_disagree` (rule 4) before the
/// `crossing` (cause `declarative`) guard of a written-through landing is
/// reached; that guard's own cases are `rq-t1-declarative` above.
#[test]
fn rq_t1_claim_raised_keep_declarative() {
    let s = rq_t1_raised("rq-t1-raised-declarative", "", "int n();", "stay legacy::dep_anchor\n");
    let c = s.claim("names.def", "dep_anchor");
    assert_eq!((c.stance, c.reason), (Stance::Refuse, Reason::UsesDisagree), "{c:?}\n{}", dump(&s));
    assert_eq!(c.pins, ["legacy::local_mover()"], "{c:?}");
    assert_eq!(c.votes, 2, "{c:?}");
}

/// F1, the variant that stays legal: a raised keep whose chain stringizes the
/// argument (`#n`) is no refusal (design macro-sites §6 A1: a stringized use is
/// a note, and verify's G-str proves the string's change, WP-365). The claim is
/// the rung-3 `replace`, and carries `stringized NAME`.
#[test]
fn rq_t1_claim_raised_keep_stringized_is_noted() {
    let s = rq_t1_raised(
        "rq-t1-raised-stringized",
        "",
        "inline int stays(int k) { const char *s = #n; (void)s; return n() + k; }",
        "stay legacy::dep_anchor\nstay legacy::stays\n",
    );
    let c = s.claim("names.def", "dep_anchor");
    assert_eq!(
        (c.stance, c.image.as_str(), c.votes),
        (Stance::Replace, "::legacy::dep_anchor", 2),
        "{c:?}\n{}",
        dump(&s)
    );
    assert_eq!(c.notes, ["stringized NAME"], "{c:?}");
}

/// F2 (a): two landings of one site that refuse on their own, with different
/// pins: through `V` (in `__VA_OPT__`) it names `legacy::v`, and inside
/// `namespace other`, through `V` again, the alias `other::legacy` makes it
/// `legacy::inner::v`. The site refuses with the first refusal's reason
/// (`crossing`) and the union of the refusals' pins (§11.8, §11.9). (Before
/// WP-374 the first landing went through a `##` operand, `e + e##_t`; Kiln's
/// fates make that paste edge the site's, `rq_t1_claim_site_guard_beside_own_refusal`.)
/// The alias is kept because `legacy::inner::w`, which it reaches, stays.
#[test]
fn rq_t1_claim_refusals_union_their_pins() {
    let c = t1_claim(
        "rq-t1-refusals-union",
        "namespace legacy { inline int v = 1; namespace inner { inline int v = 2; inline int w = 0; } }\nnamespace other { namespace legacy = ::legacy::inner; inline int k() { return legacy::w; } }\n#define V(...) (0 __VA_OPT__(+ __VA_ARGS__))\n#define BOTH(x) inline int f1() { return V(x); } namespace other { inline int f2() { return V(x); } }\nBOTH(legacy::v)\nint main() { return f1() * 10 + other::f2() == 12 ? 0 : 1; }\n",
        "stay legacy::inner::w\n",
        "legacy::v",
    );
    assert_eq!((c.stance, c.reason, c.votes), (Stance::Refuse, Reason::Crossing, 2), "{c:?}");
    assert_eq!(c.pins, ["legacy::inner::v", "legacy::v"], "{c:?}");
    assert_eq!(c.notes, ["cause va_opt"], "{c:?}");
}

/// The program above where all of `legacy::inner` moves. The alias names `::acme::inner`, so the
/// landing in `other` keeps its text and has nothing to refuse. The one at file scope
/// still refuses, with its own pin alone.
#[test]
fn rq_t1_claim_refusal_beside_a_landing_that_a_respelled_alias_keeps() {
    let c = t1_claim(
        "rq-t1-refusal-alias",
        "namespace legacy { inline int v = 1; namespace inner { inline int v = 2; } }\nnamespace other { namespace legacy = ::legacy::inner; }\n#define V(...) (0 __VA_OPT__(+ __VA_ARGS__))\n#define BOTH(x) inline int f1() { return V(x); } namespace other { inline int f2() { return V(x); } }\nBOTH(legacy::v)\nint main() { return f1() * 10 + other::f2() == 12 ? 0 : 1; }\n",
        "",
        "legacy::v",
    );
    assert_eq!((c.stance, c.reason, c.votes), (Stance::Refuse, Reason::Crossing, 2), "{c:?}");
    assert_eq!(c.pins, ["legacy::v"], "{c:?}");
    assert_eq!(c.notes, ["cause va_opt"], "{c:?}");
}

/// A3: a site whose fates refuse (`v` is a paste edge through `P`) and whose
/// other landing refuses on its own (`__VA_OPT__` through `V`): the landing's
/// refusal is named (it writes nothing either way), and the site's guard is a
/// cause too (it would refuse the edit the landing's cure leaves): both causes
/// are noted and the refusal is pinned by the union over every landing.
/// The alias is kept because `legacy::inner::w`, which it reaches, stays.
#[test]
fn rq_t1_claim_site_guard_beside_own_refusal() {
    let c = t1_claim(
        "rq-t1-site-and-own",
        "namespace legacy { inline int v = 1; inline int v_t = 3; namespace inner { inline int v = 2; inline int w = 0; } }\nnamespace other { namespace legacy = ::legacy::inner; inline int k() { return legacy::w; } }\n#define P(e) (e + e##_t)\n#define V(...) (0 __VA_OPT__(+ __VA_ARGS__))\n#define BOTH(x) inline int f1() { return P(x); } namespace other { inline int f2() { return V(x); } }\nBOTH(legacy::v)\nint main() { return f1() * 10 + other::f2() == 42 ? 0 : 1; }\n",
        "stay legacy::inner::w\n",
        "legacy::v",
    );
    assert_eq!((c.stance, c.reason, c.votes), (Stance::Refuse, Reason::Crossing, 2), "{c:?}");
    assert_eq!(c.pins, ["legacy::inner::v", "legacy::v"], "{c:?}");
    assert!(c.notes.iter().any(|n| n == "cause paste_edge"), "{c:?}");
    assert!(c.notes.iter().any(|n| n == "cause va_opt"), "{c:?}");
}

/// The same site counted (review round 2): the site's cause and the landing's
/// are each counted once.
#[test]
fn rq_t1_claim_site_guard_beside_own_refusal_counted() {
    let src = "namespace legacy { inline int v = 1; inline int v_t = 3; namespace inner { inline int v = 2; inline int w = 0; } }\nnamespace other { namespace legacy = ::legacy::inner; inline int k() { return legacy::w; } }\n#define P(e) (e + e##_t)\n#define V(...) (0 __VA_OPT__(+ __VA_ARGS__))\n#define BOTH(x) inline int f1() { return P(x); } namespace other { inline int f2() { return V(x); } }\nBOTH(legacy::v)\nint main() { return f1() * 10 + other::f2() == 42 ? 0 : 1; }\n";
    let s = one("rq-t1-site-and-own-counted", &[("m.cpp", src)], None, "stay legacy::inner::w\n");
    let c = s.claim("m.cpp", "legacy::v");
    assert_eq!(c.pins, ["legacy::inner::v", "legacy::v"], "{c:?}");
    let counters = s.claim_counters();
    assert_eq!(counters.get("m4.rq.t1.paste_edge"), Some(&1), "{counters:?}");
    assert_eq!(counters.get("m4.rq.t1.va_opt"), Some(&1), "{counters:?}");
}

/// The two programs above where all of `legacy::inner` moves. The alias names
/// `::acme::inner`, so the landing in `other` keeps its text, and the one beside `##` wants
/// `acme::v`. One argument cannot be both: the site refuses because its uses disagree, before
/// either guard is a cause.
#[test]
fn rq_t1_claim_site_guard_beside_a_landing_that_a_respelled_alias_keeps() {
    let src = "namespace legacy { inline int v = 1; inline int v_t = 3; namespace inner { inline int v = 2; } }\nnamespace other { namespace legacy = ::legacy::inner; }\n#define P(e) (e + e##_t)\n#define V(...) (0 __VA_OPT__(+ __VA_ARGS__))\n#define BOTH(x) inline int f1() { return P(x); } namespace other { inline int f2() { return V(x); } }\nBOTH(legacy::v)\nint main() { return f1() * 10 + other::f2() == 42 ? 0 : 1; }\n";
    let s = one("rq-t1-site-alias", &[("m.cpp", src)], None, "");
    let c = s.claim("m.cpp", "legacy::v");
    let counters = s.claim_counters();
    assert_eq!((c.stance, c.reason, c.votes), (Stance::Refuse, Reason::UsesDisagree, 2), "{c:?}");
    assert_eq!(c.pins, ["legacy::inner::v", "legacy::v"], "{c:?}");
    assert_eq!(c.notes, [""; 0], "{c:?}");
    assert_eq!(counters["m4.rq.refused.uses_disagree"], 1, "{counters:?}");
    assert_eq!(counters.get("m4.rq.t1.paste_edge"), None, "{counters:?}");
    assert_eq!(counters.get("m4.rq.t1.va_opt"), None, "{counters:?}");
}

/// A keep raised by rule 3 written through a guarded landing (`By::Through`,
/// review round 2): the keeping landing's chain passes `__VA_OPT__` (its own
/// guard, cause `va_opt`) and its argument's last token is a `##` operand
/// (`n##_tag`, the site's fates: cause `paste_edge`). The refusal names both
/// causes and counts the site's.
#[test]
fn rq_t1_claim_site_guard_beside_raised_through() {
    let s = rq_t1_raised(
        "rq-t1-raised-through-site",
        "#define V(...) (0 __VA_OPT__(+ __VA_ARGS__))\n",
        "inline int stays(int dep_anchor_tag) { return V(n()) + n##_tag; }",
        "stay legacy::dep_anchor\nstay legacy::dep_anchor_tag\nstay legacy::stays\n",
    );
    let c = s.claim("names.def", "dep_anchor");
    assert_eq!(c.stance, Stance::Refuse, "{c:?}");
    assert!(c.notes.iter().any(|n| n == "cause va_opt"), "{c:?}");
    assert!(c.notes.iter().any(|n| n == "cause paste_edge"), "{c:?}");
    let counters = s.claim_counters();
    assert_eq!(counters.get("m4.rq.t1.paste_edge"), Some(&1), "{counters:?}");
}

/// `names.def`'s `NAME(f)` read twice in one observer: as argument text (tier
/// 1; `NAME` stringizes it) in `legacy::a`, and, once `NAME` is a function, as
/// file text (tier 0) in `legacy::b`. Both keep. The two claims are one site
/// (`spec/migrate.md` §11.8), and the merged claim keeps the tier-1 landing's
/// `stringized NAME` note (F2 (b)).
#[test]
fn rq_t1_claim_merged_keeps_the_landing_notes() {
    let s = one(
        "rq-t1-merge-notes",
        &[
            ("names.def", "NAME(f)\n"),
            (
                "m.cpp",
                "namespace legacy {\ninline int f() { return 1; }\n#define NAME(e) ((void)#e, e())\ninline int a() { return 0 +\n#include \"names.def\"\n; }\n#undef NAME\ninline int NAME(int (*p)()) { return p(); }\ninline int b() { return 0 +\n#include \"names.def\"\n; }\n}\nint main() { return legacy::a() + legacy::b() - 2; }\n",
            ),
        ],
        None,
        "",
    );
    let c = s.claim("names.def", "f");
    assert_eq!(c.stance, Stance::Keep, "{c:?}");
    assert_eq!(c.notes, ["stringized NAME"], "{c:?}");
}

/// WP-375 (`spec/migrate.md` §11.8): `names.def`'s `NAME(legacy::f)` read
/// twice in one observer, as argument text (tier 1; `NAME` stringizes it) and,
/// once `NAME` is a function, as code (tier 0), both respelled `acme::f`. The
/// tier-0 reading is one more landing of the tier-1 site, its pieces written as
/// one spelled piece too, so the two agree (rule 2): one `replace`, tiers 0 and
/// 1, votes summed. Before WP-375 the tier-0 pieces stayed structured and the
/// map failed ("two names write different text").
#[test]
fn rq_t1_claim_tier0_and_tier1_same_text_unify() {
    let s = one(
        "rq-t1-merge-t0-t1",
        &[
            ("names.def", "NAME(legacy::f)\n"),
            (
                "m.cpp",
                "namespace legacy { inline int f() { return 1; } }\n#define NAME(e) ((void)#e, e())\ninline int a() { return 0 +\n#include \"names.def\"\n; }\n#undef NAME\ninline int NAME(int (*p)()) { return p(); }\ninline int b() { return 0 +\n#include \"names.def\"\n; }\nint main() { return a() + b() - 2; }\n",
            ),
        ],
        None,
        "",
    );
    let c = s.claim("names.def", "legacy::f");
    assert_eq!(
        (c.stance, c.image.as_str(), c.tiers, c.votes),
        (Stance::Replace, "acme::f", tiers::T0 | tiers::T1, 2),
        "{c:?}\n{}",
        dump(&s)
    );
    assert_eq!(c.notes, ["stringized NAME"], "{c:?}");
}

/// `m.cpp` of an X-macro case whose readings bind two entities: `names.def`'s
/// `NAME(legacy::v)` is read at tier 1 inside `namespace other`, where the
/// alias `other::legacy` makes it `legacy::inner::v`, and at tier 0 at file
/// scope, where it is `legacy::v`.
const T0_T1_TWO_ENTITIES: &str = "namespace legacy { inline int v = 1; namespace inner { inline int v = 2; } }\nnamespace other { namespace legacy = ::legacy::inner; }\nnamespace other {\n#define NAME(e) inline int f1() { return e; }\n#include \"names.def\"\n#undef NAME\n}\ninline int NAME(int x) { return x; }\ninline int f2() { return 0 +\n#include \"names.def\"\n; }\nint main() { return other::f1() * 10 + f2() == 21 ? 0 : 1; }\n";

/// WP-375 (§11.8): the readings of [`T0_T1_TWO_ENTITIES`] both move, to two
/// texts. No one text is right for both: the site refuses `uses_disagree`
/// (rule 4), pinned by the union of both readings' pins and noted with the
/// macro; never an error, never one reading's text.
#[test]
fn rq_t1_claim_tier0_and_tier1_two_keys_refuse_uses_disagree() {
    let s = one(
        "rq-t1-t0-t1-two-keys",
        &[("names.def", "NAME(legacy::v)\n"), ("m.cpp", T0_T1_TWO_ENTITIES)],
        None,
        "",
    );
    let c = s.claim("names.def", "legacy::v");
    assert_eq!(
        (c.stance, c.reason, c.tiers, c.votes),
        (Stance::Refuse, Reason::UsesDisagree, tiers::T0 | tiers::T1, 2),
        "{c:?}\n{}",
        dump(&s)
    );
    assert_eq!(c.pins, ["legacy::inner::v", "legacy::v"], "{c:?}");
    assert_eq!(c.notes, ["tier_clash NAME"], "{c:?}");
}

/// As [`rq_t1_claim_tier0_and_tier1_two_keys_refuse_uses_disagree`], with
/// `legacy::inner::v` staying: the tier-1 reading keeps (its entity stays) and
/// the tier-0 reading would write `acme::v`, which the tier-1 reading would
/// then bind to `acme::v`. Rooted they differ too (rule 3), so the site
/// refuses: before WP-375 the `replace` won over the `keep` and was written.
/// The pins are the union: the tier-0 reading's mover and the kept reading's
/// holder and found declaration are no mover, so `legacy::v` alone.
#[test]
fn rq_t1_claim_tier0_replace_beside_tier1_keep_refuses() {
    let s = one(
        "rq-t1-t0-replace-t1-keep",
        &[("names.def", "NAME(legacy::v)\n"), ("m.cpp", T0_T1_TWO_ENTITIES)],
        None,
        "stay legacy::inner::v\n",
    );
    let c = s.claim("names.def", "legacy::v");
    assert_eq!(
        (c.stance, c.reason, c.tiers, c.votes),
        (Stance::Refuse, Reason::UsesDisagree, tiers::T0 | tiers::T1, 2),
        "{c:?}\n{}",
        dump(&s)
    );
    assert_eq!(c.pins, ["legacy::v"], "{c:?}");
    assert_eq!(c.notes, ["tier_clash NAME"], "{c:?}");
}

/// `m.cpp` of an X-macro case whose tier-0 reading is never edited:
/// `names.def`'s `NAME(dep)` is read at tier 1 in the moving `legacy::mover`,
/// where `dep` is the staying `legacy::dep` (P0 spells `legacy::dep`), and at
/// tier 0 in `k2`, where `dep` is a local (class L).
const T0_LOCAL_T1_EDIT: &str = "namespace legacy {\nint dep();\n}\nnamespace legacy {\ninline int mover() { return 0\n#define NAME(n) + n()\n#include \"names.def\"\n; }\n#undef NAME\n}\ninline int NAME(int x) { return x; }\ninline int k2() { int dep = 2; return\n#include \"names.def\"\n; }\nint legacy::dep() { return 1; }\nint main() { return legacy::mover() + k2() - 3; }\n";

/// WP-375 (§11.8 rule 1): [`T0_LOCAL_T1_EDIT`]'s tier-0 reading is a local,
/// never edited, beside a tier-1 reading that edits: the site refuses
/// `uses_disagree`. Before WP-375 the tier-1 `replace` was written alone and the
/// local's reading became `NAME(legacy::dep)`.
#[test]
fn rq_t1_claim_tier0_local_beside_tier1_edit_refuses() {
    let s = one(
        "rq-t1-t0-local",
        &[("names.def", "NAME(dep)\n"), ("m.cpp", T0_LOCAL_T1_EDIT)],
        None,
        "stay legacy::dep\n",
    );
    let c = s.claim("names.def", "dep");
    assert_eq!(
        (c.stance, c.reason, c.tiers, c.votes),
        (Stance::Refuse, Reason::UsesDisagree, tiers::T0 | tiers::T1, 2),
        "{c:?}\n{}",
        dump(&s)
    );
    assert_eq!(c.notes, ["tier_clash NAME"], "{c:?}");
}

/// WP-375 (§11.8), the same rule at tier 0: `body.inc` included twice as code
/// in one observer, inside `namespace other` (where the alias `other::legacy`
/// makes `legacy::v` name `legacy::inner::v`) and at file scope (`legacy::v`).
/// Both readings move, to two texts: the site refuses `uses_disagree`, pinned
/// by the union of both readings' pins, `votes` 2. Before WP-375 the map
/// failed ("two names write different text").
/// The alias is kept because `legacy::inner::w`, which it reaches, stays.
#[test]
fn rq_claim_tier0_twice_two_texts_refuse_uses_disagree() {
    let s = one(
        "rq-t0-twice-two-texts",
        &[
            ("body.inc", "inline int g() { return legacy::v; }\n"),
            (
                "m.cpp",
                "namespace legacy { inline int v = 1; namespace inner { inline int v = 2; inline int w = 0; } }\nnamespace other { namespace legacy = ::legacy::inner; inline int k() { return legacy::w; } }\nnamespace other {\n#include \"body.inc\"\n}\n#include \"body.inc\"\nint main() { return other::g() * 10 + g() == 21 ? 0 : 1; }\n",
            ),
        ],
        None,
        "stay legacy::inner::w\n",
    );
    let c = s.claim("body.inc", "legacy::v");
    assert_eq!(
        (c.stance, c.reason, c.tiers, c.votes),
        (Stance::Refuse, Reason::UsesDisagree, tiers::T0, 2),
        "{c:?}\n{}",
        dump(&s)
    );
    assert_eq!(c.pins, ["legacy::inner::v", "legacy::v"], "{c:?}");
}

/// The program above where all of `legacy::inner` moves. The alias names `::acme::inner`, so
/// the reading in `other` keeps its text, and the one at file scope writes `acme::v`. Tier 0
/// writes it for both, and that is WRONG in `other`. A proposal is not a promise: the
/// comparison refuses this image, and that is the design. `slip verify` must go on refusing
/// it (`an_alias_that_makes_one_line_two_names_is_refused_by_the_judge` in `migrate_run`,
/// with the values).
#[test]
fn rq_claim_tier0_twice_one_kept_by_a_respelled_alias_proposes_the_other() {
    let s = one(
        "rq-t0-twice-alias",
        &[
            ("body.inc", "inline int g() { return legacy::v; }\n"),
            (
                "m.cpp",
                "namespace legacy { inline int v = 1; namespace inner { inline int v = 2; } }\nnamespace other { namespace legacy = ::legacy::inner; }\nnamespace other {\n#include \"body.inc\"\n}\n#include \"body.inc\"\nint main() { return other::g() * 10 + g() == 21 ? 0 : 1; }\n",
            ),
        ],
        None,
        "",
    );
    let c = s.claim("body.inc", "legacy::v");
    assert_eq!(
        (c.stance, c.image.as_str(), c.tiers),
        (Stance::Replace, "acme::v", tiers::T0),
        "{c:?}\n{}",
        dump(&s)
    );
}

/// `lookup.h` of the C-linkage cases below: `legacy::sys::c_fn` has C language
/// linkage (WP-329's `wp329_retained_*` shape).
const C_LINKAGE_LOOKUP: &str = "#pragma once\nnamespace legacy {\nint outside() { return 0; }\nnamespace sys {\nint moving() { return 0; }\nvoid run();\nextern \"C\" int c_fn(int);\nint moving2() { return 0; }\n}\n}\n";

/// The tier-0 reading of `names.def`'s `DECL(c_fn)`: with `DECL` a type, the
/// bytes declare `c_fn` (parenthesized), an unqualified redeclaration of the
/// C-linkage `legacy::sys::c_fn` at file scope.
const C_LINKAGE_T0: &str = "typedef int DECL;\nextern \"C++\" { extern \"C\"\n#include \"names.def\"\n(int x) { return x; } }\n";

/// `main.cpp` of a C-linkage case: `body`, then a `main` that calls `extra`.
fn c_linkage_main(body: &str, extra: &str) -> String {
    format!(
        "#include \"lookup.h\"\nusing namespace legacy;\nvoid sys::run() {{}}\n{body}int main() {{ sys::run(); return sys::c_fn(0){extra} + outside() + sys::moving() + sys::moving2(); }}\n"
    )
}

/// WP-375 review F2 (`kept`): a certified retained spelling (WP-329, Kiln
/// WP-4731) never reaches a site whose bytes are also macro argument text.
/// `names.def`'s `DECL(c_fn)` read once as code, where it is an unqualified
/// C-linkage redeclarator, keeps (Kiln certifies its spelling); read also at
/// tier 1 (`DECL` a macro whose body calls its argument), Kiln answers the same
/// query with no evidence and the site refuses `declarator_placement_unknown` at
/// tiers 0 and 1, never a keep. So `kept` sees no `KeepSpelling`, and one there
/// fails the map as a defect. Should Kiln certify this declarator, this test fails
/// first: `kept` must then keep the key (one entity) and is tested here.
#[test]
fn rq_t1_claim_c_linkage_declarator_also_argument_text_uncertified() {
    let t1 =
        "#define DECL(n) inline int use() { return n(0); }\n#include \"names.def\"\n#undef DECL\n";
    let cases = [
        (
            "rq-t1-c-linkage-t0-only",
            c_linkage_main(C_LINKAGE_T0, ""),
            Stance::Keep,
            Reason::None,
            tiers::T0,
            1,
        ),
        (
            "rq-t1-c-linkage-t0-t1",
            c_linkage_main(&format!("{C_LINKAGE_T0}{t1}"), " + use()"),
            Stance::Refuse,
            Reason::DeclaratorPlacementUnknown,
            tiers::T0 | tiers::T1,
            2,
        ),
    ];
    for (name, main, stance, reason, tiers, votes) in cases {
        let files = [
            ("lookup.h", C_LINKAGE_LOOKUP),
            ("names.def", "DECL(c_fn)\n"),
            ("main.cpp", main.as_str()),
        ];
        // Without its `stay` the function moves since WP-1075, and both readings keep the name.
        let policy = "stay legacy::sys::run\nstay legacy::sys::c_fn(int)\n";
        let s = one(name, &files, None, policy);
        let c = s.claim("names.def", "c_fn");
        assert_eq!(
            (c.stance, c.reason, c.tiers, c.votes),
            (stance, reason, tiers, votes),
            "{name}: {c:?}\n{}",
            dump(&s)
        );
    }
}

/// §11.3 (WP-366 §1): each component of a tier-1 name must be located by
/// `Sites::name_token` at tier 1, whose bytes must be the identifier's
/// spelling. A line splice inside `legacy` and a UCN in `fé` make the
/// token's bytes differ from the name, so the name is class X, refused at the
/// invocation, never a tier-1 claim: the range checks alone would admit both
/// (F2 (c): without the `name_token` check the splice is respelled `acme::f`
/// and the UCN refused `spell_rejected`).
#[test]
fn rq_t1_claim_token_not_its_spelling_is_class_x() {
    let cases = [
        (
            "rq-t1-splice",
            "#define C(e) (e)\nnamespace legacy { inline int f() { return 1; } }\nint main() { return C(leg\\\nacy::f()) - 1; }\n",
        ),
        (
            "rq-t1-ucn",
            "#define C(e) (e)\nnamespace legacy { inline int f\u{e9}() { return 1; } }\nint main() { return C(legacy::f\\u00e9()) - 1; }\n",
        ),
    ];
    for (name, src) in cases {
        let s = one(name, &[("m.cpp", src)], None, "");
        let t1: Vec<&ClaimView> = s.claims().iter().filter(|c| c.tiers == tiers::T1).collect();
        assert!(t1.is_empty(), "{name}: {t1:#?}");
        let c = s.claim("m.cpp", "C");
        assert_eq!(
            (c.stance, c.reason, c.tiers),
            (Stance::Refuse, Reason::Crossing, tiers::X),
            "{name}: {c:?}"
        );
    }
}

/// WP-378's owned template and the macro that instantiates its static data
/// member (LLVM's `LLVM_INSTANTIATE_REGISTRY` shape): the macro opens the
/// namespace itself, so the names of its explicit instantiation are held by that
/// namespace (Kiln: an explicit instantiation of a function or variable declares
/// nothing, `spec/ast.md` §18.3).
const WP378_OWN: &str = "#pragma once\nnamespace legacy {\n\
    template<class T> struct R { static T* h; typedef T type; typedef T node; };\n\
    struct G {};\nusing GR = R<G>;\n}\n\
    #define INST(C) namespace legacy { \\\n\
    template<class T> T* R<T>::h = nullptr; \\\n\
    template C::node* R<C::type>::h; }\n";

/// WP-378 (`spec/landed/migrate/WP-378.md`): the macro-body refusal at `INST(GR)`
/// pins the moving units its X names find (`legacy::R` since WP-387; before,
/// `legacy::GR` too), never their holder, the namespace `legacy`; nor do its body sites (`m4.rq.x.body_pins`). Before, it also pinned `legacy`, which no members
/// fact records as a unit: the next fold stopped the run (`unit_unknown`).
#[test]
fn wp378_explicit_instantiation_pins_found_units_never_the_namespace() {
    let a = "#include \"own.h\"\nusing namespace legacy;\nINST(GR)\n\
        int user() { return R<G>::h ? 1 : 0; }\n";
    let s = one("wp378-inst", &[("own.h", WP378_OWN), ("a.cpp", a)], None, "");
    // Since WP-387 the tail never decides (H1 (a)): `C::node` and `R<C::type>`
    // are no longer X by their tails, so the macro-body site pins the one X
    // row's unit, `legacy::R`.
    assert_refused_pins(&s, "a.cpp", "INST", Reason::MacroBody, &["legacy::R"]);
    // Since WP-373 the first line's `R` (the definition's qualifier, wholly in
    // the owned replacement list) is a tier-2 site of its own (§11.8): a
    // declarative name there refuses `macro_body` (cause `declarative`), pinned
    // by `legacy::R` alone. Since WP-387 (H1 (a): the tail `C::type` no longer
    // decides) the explicit instantiation's `R` is one as well. Each holds
    // `legacy::R` alone, never the namespace that holds the names.
    let t2: Vec<&ClaimView> =
        s.claims().iter().filter(|c| c.file == "own.h" && c.text == "R" && c.tiers == 4).collect();
    assert_eq!(t2.len(), 2, "{:?}", s.claims());
    for c in &t2 {
        assert_eq!((c.stance, c.reason), (Stance::Refuse, Reason::MacroBody), "{t2:?}");
        assert_eq!(c.pins, ["legacy::R"], "{t2:?}");
        assert!(c.notes.iter().any(|n| n == "cause declarative"), "{t2:?}");
    }
    // No row of the body is X any more, so it has no macro-body site
    // (`m4.rq.x.body_pins`): the refusal at `INST(GR)` is its tier-2 sites'.
    assert!(s.body_sites.is_empty(), "{:?}", s.body_sites);
    let counters = s.claim_counters();
    assert_eq!(counters.get("m4.rq.pin_none.no_unit_holder"), None, "{counters:?}");
}

/// WP-378, flipped by Kiln WP-5011 (WP-383): the units the names find stay
/// (`legacy::GR`, by policy), and the holder of the directive's names is no
/// longer the namespace but the directive's written declaration, whose unit is
/// the instantiation's (`legacy::R`, moving). The site is refused for its
/// reason (`macro_body`) and pins that unit: it is no `pin none`, and no
/// namespace is set aside (`m4.rq.pin_none.no_unit_holder` absent).
/// `GRT` is a read-only header's macro, so its body name is class X (an owned
/// macro's body is tier-2 text since WP-373: below, it is written rooted).
#[test]
fn wp378_directive_holder_pins_its_unit_never_pin_none() {
    let own = "#pragma once\nnamespace legacy {\ntemplate<class T> struct R { static int h; };\n\
        template<class T> int R<T>::h = 0;\nstruct G {};\nusing GR = G;\n}\n";
    let a = "#include \"own.h\"\n#include \"dep/grt.h\"\nnamespace legacy { template int R<GRT>::h; }\n\
        int user() { return legacy::R<legacy::G>::h; }\n";
    let files = [("own.h", own), ("dep/grt.h", "#pragma once\n#define GRT GR\n"), ("a.cpp", a)];
    let s = one("wp378-holder", &files, Some("dep"), "stay legacy::GR\n");
    assert_refused_pins(&s, "a.cpp", "GRT", Reason::MacroBody, &["legacy::R"]);
    let counters = s.claim_counters();
    assert_eq!(counters.get("m4.rq.pin_none.no_unit_holder"), None, "{counters:?}");

    // The same macro owned (WP-373): `GR` is a tier-2 site, written rooted
    // (`::legacy::GR`, the stayer's rooted spelling), so nothing is refused.
    let own = format!("{own}#define GRT GR\n");
    let a = a.replace("#include \"dep/grt.h\"\n", "");
    let s = one("wp378-holder-owned", &[("own.h", &own), ("a.cpp", &a)], None, "stay legacy::GR\n");
    let c = s.claim("own.h", "GR");
    assert_eq!(
        (c.stance, c.image.as_str(), c.tiers),
        (Stance::Replace, "::legacy::GR", 4),
        "{:?}",
        s.claims()
    );
    assert_eq!(s.claim_counters().get("m4.rq.pin_none.no_unit_holder"), None);
}

/// WP-379's reduced `IntrinsicImpl.inc` (`spec/landed/migrate/WP-379.md`): the
/// owned part of `legacy::Intrinsic`, a generated per-target enumeration that
/// stays (its opening is read-only), and the includer's directive. `IMPL` is the
/// generated definition, written at file scope through the directive.
const WP379_OWN: &str = "#pragma once\nnamespace legacy {\nint owned_fn();\n\
    namespace Intrinsic {\ntypedef unsigned ID;\n\
    enum IndependentIntrinsics : unsigned { not_intrinsic = 0, abs = 1 };\n\
    ID getForBuiltin(const char *name);\n}\n}\n#include \"gen/IntrinsicsT.h\"\n";
const WP379_TARGET: &str = "#pragma once\nnamespace legacy {\nnamespace Intrinsic {\n\
    enum TIntrinsics : unsigned { t_add = 10 };\n}\n}\n";
const WP379_IMPL: &str = "Intrinsic::ID Intrinsic::getForBuiltin(const char *name) {\n\
    return *name == 't' ? unsigned(Intrinsic::t_add) : unsigned(Intrinsic::abs);\n}\n";
/// What the generated definition's names find stays: the run's state from its
/// second round on.
const WP379_POLICY: &str = "stay legacy::Intrinsic::ID\nstay legacy::Intrinsic::getForBuiltin\n\
    stay legacy::Intrinsic::IndependentIntrinsics\n";

/// One round of the WP-379 shape, `impl` included by `a.cpp` after its directive
/// from `impl_path`, with `gen` read-only. With `mover`, the owned part of
/// `Intrinsic` also has a class that moves, so there is an `acme::Intrinsic`.
/// Without it that namespace is not opened (WP-932).
fn wp379_case(name: &str, impl_path: &str, impl_text: &str, a: &str, mover: bool) -> Seen {
    let own = if mover {
        WP379_OWN.replace("typedef unsigned ID;\n", "struct Own { };\ntypedef unsigned ID;\n")
    } else {
        WP379_OWN.to_owned()
    };
    run(&Case {
        name,
        files: &[
            ("own.h", &own),
            ("gen/IntrinsicsT.h", WP379_TARGET),
            (impl_path, impl_text),
            ("a.cpp", a),
        ],
        readonly: Some("gen"),
        policy: WP379_POLICY,
        mains: &["a.cpp"],
        patch_a: None,
        from: "legacy",
        plants: &[],
        wraps: Wraps::Wired,
        whole: false,
        decline: &[],
    })
    .pop()
    .unwrap()
}

/// WP-379: the generated definition's file-scope names find only stayers, but
/// the pair of `using namespace legacy;` gives `Intrinsic` a second side
/// (`acme::Intrinsic`). The pair is written with and without that second side.
#[test]
fn wp379_generated_name_through_a_pair() {
    let a = "#include \"own.h\"\nusing namespace legacy;\n\
        namespace legacy { int owned_fn() { return 1; } }\n\
        #include \"gen/IntrinsicImpl.inc\"\n\
        int user() { return owned_fn() + int(Intrinsic::getForBuiltin(\"t\")); }\n";
    // The pair brings the mover the includer names through the kept directive.
    for mover in [true, false] {
        let tag = format!("wp379-generated-{mover}");
        let s = wp379_case(&tag, "gen/IntrinsicImpl.inc", WP379_IMPL, a, mover);
        let refused: Vec<&ClaimView> = s
            .claims()
            .iter()
            .filter(|c| c.file == "IntrinsicImpl.inc" && c.stance == Stance::Refuse)
            .collect();
        assert!(refused.is_empty(), "{refused:#?}\n{}", dump(&s));
        let counters = s.claim_counters();
        assert_eq!(counters.get("m4.rq.udir.unpaired"), Some(&0), "{counters:?}");
        assert_eq!(counters.get("m4.rq.udir.pair"), Some(&1), "{counters:?}");
        let uses: Vec<&str> = s
            .claims()
            .iter()
            .filter(|c| c.file == "a.cpp" && c.text == "owned_fn" && c.stance == Stance::Replace)
            .map(|c| c.image.as_str())
            .collect();
        assert!(uses.is_empty(), "{uses:?}\n{}", dump(&s));
    }
}

/// The same definition written in an owned macro's body is the macro path's (`macro_body`, tier 2), and the pair
/// is written. Since WP-373 the refusal is the body site's own: the
/// definition's declarator name `Intrinsic::getForBuiltin` in `defs.h`, cause
/// `declarative`, where the class X invocation was refused before.
#[test]
fn wp379_macro_body_name_through_a_pair_keeps_it() {
    let defs =
        format!("#pragma once\n#define DEFINE_GET_FOR_BUILTIN {}\n", WP379_IMPL.replace('\n', " "));
    let a = "#include \"own.h\"\n#include \"defs.h\"\nusing namespace legacy;\n\
        namespace legacy { int owned_fn() { return 1; } }\nDEFINE_GET_FOR_BUILTIN\n\
        int user() { return owned_fn() + int(Intrinsic::getForBuiltin(\"t\")); }\n";
    // Without an `acme::Intrinsic` the body's name has one side, and is kept.
    let s = wp379_case("wp379-macro-unsplit", "defs.h", &defs, a, false);
    let c = s.claim("defs.h", "Intrinsic::getForBuiltin");
    assert_eq!(c.stance, Stance::Keep, "{c:?}\n{}", dump(&s));
    assert_eq!(s.claim_counters().get("m4.rq.udir.pair"), Some(&1));
    let s = wp379_case("wp379-macro", "defs.h", &defs, a, true);
    let c = s.claim("defs.h", "Intrinsic::getForBuiltin");
    assert_eq!(
        (c.stance, c.reason, c.tiers),
        (Stance::Refuse, Reason::MacroBody, 4),
        "{c:?}\n{}",
        dump(&s)
    );
    assert!(c.notes.iter().any(|n| n == "cause declarative"), "{c:?}");
    assert!(
        !s.claims().iter().any(|c| c.file == "a.cpp" && c.text == "DEFINE_GET_FOR_BUILTIN"),
        "{}",
        dump(&s)
    );
    let counters = s.claim_counters();
    assert_eq!(counters.get("m4.rq.udir.pair"), Some(&1), "{counters:?}");
    assert_eq!(counters.get("m4.rq.udir.unpaired"), Some(&0), "{counters:?}");
}

// ---------------------------------------------------------------------------
// WP-389: an instantiated definition with no text of its own (§11.2 H)

/// The shapes of the instantiated definition Kiln lists among the members of
/// the opening its pattern is written in, with no text of its own: a static
/// data member's out-of-line definition instantiated by a member directive
/// (WP-378's `R`), by use (LLVM `Chrono.h`'s `detail::unit`), by a class
/// directive (`PassManager.h`'s analysis proxies' `Key`) and through a member
/// class template (`FunctionExtras.h`'s `UniqueFunctionBase`'s callbacks), and
/// a static data member template's (the variable-template instance rule,
/// WP-316). Each names `(tag, template, source)`; `m` moves, the template
/// stays, so the root is renamed with wraps.
const WP389_SHAPES: [(&str, &str, &str); 5] = [
    (
        "member-directive",
        "R",
        "template<class T> struct R { static int h; };\n\
         template<class T> int R<T>::h = 0;\n\
         int m() { return 1; }\n}\n\
         namespace legacy { template int R<int>::h; }\n\
         int u() { return legacy::R<int>::h + legacy::m(); }\n",
    ),
    (
        "implicit",
        "U",
        "template<class T> struct U { static const char v[]; };\n\
         template<class T> const char U<T>::v[] = \"\";\n\
         int m() { return 1; }\n}\n\
         int u() { return legacy::U<int>::v[0] + legacy::m(); }\n",
    ),
    (
        "class-directive",
        "P",
        "template<class T> struct P { static int key; int f() { return key; } };\n\
         template<class T> int P<T>::key;\n\
         int m() { return 1; }\n}\n\
         namespace legacy { template struct P<int>; }\n\
         int u() { return legacy::P<int>().f() + legacy::m(); }\n",
    ),
    (
        "member-class-template",
        "UB",
        "template<class R> struct UB { template<class C> struct H { static int cb; }; };\n\
         template<class R> template<class C> int UB<R>::H<C>::cb = 0;\n\
         int m() { return 1; }\n}\n\
         int u() { return legacy::UB<int>::H<char>::cb + legacy::m(); }\n",
    ),
    (
        "member-variable-template",
        "V",
        "template<class T> struct V { template<class U> static int t; };\n\
         template<class T> template<class U> int V<T>::t = 0;\n\
         int m() { return 1; }\n}\n\
         int u() { return legacy::V<int>::t<char> + legacy::m(); }\n",
    ),
];

/// WP-389 (`spec/migrate.md` §11.2 H): under a root renamed with wraps, an
/// instantiated definition with no `decl_extents` row takes the segment of the
/// definition Kiln records it was instantiated from (`Ast::instantiated_from`),
/// the stayer segment its template is written in: π `S`, σ `S`, no break of H.
/// It took `M` before (text in no segment), a broken basis (RQ-1) that froze
/// the observer (lib/IR's `PassManager.cpp` and `PassTimingInfo.cpp`,
/// `SupportTests`' `Chrono.cpp`).
#[test]
fn wp389_instantiated_definition_takes_its_patterns_segment() {
    let mut broken = Vec::new();
    for (tag, template, body) in WP389_SHAPES {
        let src = format!("namespace legacy {{\n{body}");
        let policy = format!("stay legacy::{template}\n");
        let s = one(&format!("wp389-{tag}"), &[("a.cpp", &src)], None, &policy);
        assert!(s.survey_error.is_none(), "{tag}: {:?}", s.survey_error);
        if !s.h_violations.is_empty() || s.census.is_err() {
            broken.push(format!("{tag}: {:?} {:?}", s.h_violations, s.census));
            continue;
        }
        assert_eq!(s.counters["m4.rq.h_violation"], 0, "{tag}");
        assert_eq!(s.side("legacy::m()", 4), Side::M, "{tag}: {:#?}", s.decls);
        assert_eq!(s.side(&format!("legacy::{template}"), 2), Side::S, "{tag}: {:#?}", s.decls);
    }
    assert!(broken.is_empty(), "{broken:#?}");
}

/// WP-389's control: the placement is the pattern's, not a waiver. With the
/// root renamed whole over the same stay (`Case::whole`), the instance takes the
/// root's side (`M`) as its pattern does, and the basis is broken (RQ-1), as
/// the template's own declarations break it.
#[test]
fn wp389_instantiated_definition_under_a_whole_rename_still_breaks_h() {
    for (tag, template, body) in WP389_SHAPES {
        let src = format!("namespace legacy {{\n{body}");
        let s = one_whole(
            &format!("wp389-whole-{tag}"),
            &[("a.cpp", &src)],
            None,
            &format!("stay legacy::{template}\n"),
        );
        let err = s.census.as_ref().unwrap_err();
        assert!(
            err.starts_with(&format!(
                "h_violation: broken basis (RQ-1): legacy::{template} (π m, σ s)"
            )),
            "{tag}: {err}"
        );
        // The template, its out-of-line definition and, but for the static
        // data member template's (whose instance Kiln does not list in the
        // opening), the instance: each member is judged, none is waived.
        let n = if tag == "member-variable-template" { 2 } else { 3 };
        assert_eq!(s.h_violations, vec![format!("legacy::{template}"); n], "{tag}");
    }
}

/// WP-389: only an instance with no text of its own takes its pattern's
/// segment. A member directive written in a wrapped opening has its own text
/// (Kiln's `decl_extents`), in the stayer run of `a.cpp`'s opening, while the
/// member it instantiates is written in `own.h`: the directive is placed by its
/// own text, `S`, and the basis is honest.
#[test]
fn wp389_written_directive_keeps_its_own_segment() {
    let own = "#pragma once\nnamespace legacy {\ntemplate<class T> struct R { static int h; };\n\
        template<class T> int R<T>::h = 0;\n}\n";
    let a = "#include \"own.h\"\nnamespace legacy {\nint m() { return 1; }\n\
        template int R<int>::h;\n}\nint u() { return legacy::R<int>::h + legacy::m(); }\n";
    let s =
        one("wp389-written-directive", &[("own.h", own), ("a.cpp", a)], None, "stay legacy::R\n");
    assert!(s.survey_error.is_none(), "{:?}", s.survey_error);
    assert!(s.h_violations.is_empty(), "{:?}\n{:#?}", s.h_violations, s.decls);
    assert!(s.census.is_ok(), "{:?}", s.census);
    assert_eq!(s.side("legacy::m()", 3), Side::M, "{:#?}", s.decls);
    assert_eq!(s.side("legacy::R<int>::h", 4), Side::S, "{:#?}", s.decls);
}

/// WP-389's rule is every instance with no text: π of a member Kiln lists with
/// no `decl_extents` row and an `instantiated_from` declaration is its
/// pattern's segment, wherever Kiln lists it (`spec/landed/migrate/WP-389.md`).
/// Here that is a class template kept by the basis (`stay legacy::R`) in a
/// root wrapped because `m` moves: the members of `R<int>` (the member
/// function, the nested class, its static member, the enumeration and its
/// enumerator, the static data member) and the hidden friend `g(R<int>)` are
/// all `S`, as their patterns in `R`'s text are. A row in `m`'s body that finds
/// one of them from the mover's side then spells the stayer's name: the ADL
/// call `g` (class A) and the member call `f` (class L) are `spell_s`.
#[test]
fn wp389_every_textless_instance_takes_its_patterns_side() {
    let src = "namespace legacy {\n\
        template<class T> struct R { static int h; int f(); struct I { static int k; }; \
        enum E { e0 }; friend int g(R) { return 2; } };\n\
        template<class T> int R<T>::h = 0;\n\
        template<class T> int R<T>::f() { return h; }\n\
        template<class T> int R<T>::I::k = 0;\n\
        int m() { R<int> r; return g(r) + R<int>::h + r.f() + R<int>::I::k + R<int>::e0; }\n\
        }\n\
        template struct legacy::R<char>;\n\
        int u() { return legacy::R<long>::h + legacy::m(); }\n";
    let s = one("wp389-reach", &[("a.cpp", src)], None, "stay legacy::R\n");
    assert!(s.survey_error.is_none(), "{:?}", s.survey_error);
    assert!(s.h_violations.is_empty(), "{:?}\n{:#?}", s.h_violations, s.instances);
    assert!(s.census.is_ok(), "{:?}", s.census);
    assert_eq!(s.side("legacy::m()", 6), Side::M, "{:#?}", s.decls);
    assert_eq!(s.side("legacy::R", 2), Side::S, "{:#?}", s.decls);
    // The instances, by name and their pattern's line: members of `R<int>`
    // (lexical context the specialisation), the hidden friend, and the
    // instantiated out-of-line definitions (lexical context the opening).
    for (name, line) in [
        ("legacy::R<int>::h", 2),
        ("legacy::R<int>::f()", 2),
        ("legacy::R<int>::I", 2),
        ("legacy::R<int>::E", 2),
        ("legacy::R<int>::e0", 2),
        ("legacy::g(legacy::R<int>)", 2),
        ("legacy::R<int>::h", 3),
        ("legacy::R<int>::I::k", 5),
        ("legacy::R<long>::f()", 2),
        ("legacy::g(legacy::R<long>)", 2),
    ] {
        assert_eq!(s.instance_side(name, line), Side::S, "{name}:{line}\n{:#?}", s.instances);
    }
    // `template struct legacy::R<char>;` is at file scope: the members of
    // `R<char>` it instantiates there are outside every root opening.
    for name in ["legacy::R<char>::f()", "legacy::R<char>::I", "legacy::g(legacy::R<char>)"] {
        assert_eq!(s.instance_side(name, 2), Side::Out, "{name}\n{:#?}", s.instances);
    }
    // In the mover `m`, the rows that find an instance find it on the
    // stayer's side, as `R` is found: no site (class A and L), `spell_s`.
    let d = dump(&s);
    let g = s.row(6, "g");
    assert_eq!((g.class, g.proposal_text.as_str()), (RowClass::A, "spell_s"), "{d}");
    let f = s.row(6, "f");
    assert_eq!((f.class, f.proposal_text.as_str()), (RowClass::L, "spell_s"), "{d}");
    assert!(!g.site && !f.site, "{d}");
}

/// WP-469 (`spec/migrate.md` §11.5): what each using-declarator outside the
/// root names, with what its anchor is spelled. One that names an overload
/// set (two overloads, a single function, a function template, a type and a
/// function of one name, a class and a variable of one name) is written with
/// no key; one of a single class,
/// variable or enumerator keeps its key, as do `using enum`, a member and an
/// inheriting-constructor using-declarator (anchored at their class) and the
/// base specifier.
const WP469_USINGS: &str = "namespace legacy { namespace a {\n\
    struct T { int k = 3; };\ninline int f() { return 1; }\ninline int f(int) { return 2; }\n\
    inline int g() { return 3; }\ntemplate <class U> int t(U) { return 4; }\ninline int v = 5;\n\
    enum E { red };\nenum class C { x, y };\nstruct N { int k = 6; };\ninline int N(int) { return 7; }\n\
    struct W { int k = 9; };\ninline int W = 10;\n\
    struct B {\n  B() {}\n  B(int) {}\n  int m() { return 8; }\n};\n} }\n\
    namespace client {\nusing legacy::a::T;\nusing legacy::a::f;\nusing legacy::a::g;\n\
    using legacy::a::t;\nusing legacy::a::v;\nusing legacy::a::red;\nusing legacy::a::N;\nusing legacy::a::W;\n\
    using enum legacy::a::C;\n\
    struct D : legacy::a::B {\n  using legacy::a::B::m;\n  using legacy::a::B::B;\n};\n\
    inline int h() {\n  T t0;\n  D d(1);\n\
    return t0.k + f() + f(1) + g() + t(1) + v + red + N(1) + W + int(x) + d.m();\n}\n}\n\
    int main() { return client::h(); }\n";

#[test]
fn wp469_a_using_declarator_of_an_overload_set_has_no_key() {
    let s = one("wp469-usings", &[("a.cpp", WP469_USINGS)], None, "");
    let d = dump(&s);
    for (text, keyed) in [
        ("legacy::a::T", true),
        ("legacy::a::v", true),
        ("legacy::a::red", true),
        ("legacy::a::C", true),
        ("legacy::a::f", false),
        ("legacy::a::g", false),
        ("legacy::a::t", false),
        ("legacy::a::N", false),
        // A class and a variable of one name: two targets, no function.
        ("legacy::a::W", false),
    ] {
        let c = s.claim("a.cpp", text);
        assert_eq!(c.stance, Stance::Replace, "{text}: {c:?}\n{d}");
        assert_eq!(c.anchor_keyed, Some(keyed), "{text}: {c:?}\n{d}");
    }
    // The base specifier and the member and inheriting-constructor
    // using-declarators are anchored at the class `B`: keyed.
    let at_b: Vec<_> = s.claims().iter().filter(|c| c.text.starts_with("legacy::a::B")).collect();
    assert_eq!(at_b.len(), 3, "{at_b:#?}\n{d}");
    for c in at_b {
        assert_eq!(c.anchor_keyed, Some(true), "{c:?}\n{d}");
    }
}

/// WP-469: a using-declarator of an overload set written in an owned macro's
/// replacement list (tier 2) keeps its key: the landings of the body combine
/// by key into one edit (`m4_identifier_using_overlay_verifies_every_landing`
/// in `slip_cli` runs it end to end).
#[test]
fn wp469_a_macro_body_using_declarator_keeps_its_key() {
    let a = "#define USING_F using legacy::a::f;\n\
             namespace legacy { namespace a { inline int f() { return 1; } inline int f(int) { return 2; } } }\n\
             namespace client { USING_F inline int h() { return f() + f(1); } }\n\
             int main() { return client::h(); }\n";
    let s = one("wp469-macro", &[("a.cpp", a)], None, "");
    let d = dump(&s);
    let c = s.claim("a.cpp", "legacy::a::f");
    assert_eq!(c.tiers & 4, 4, "{c:?}\n{d}");
    assert_eq!(c.anchor_keyed, Some(true), "{c:?}\n{d}");
}

#[test]
fn wp469_directives_keep_their_namespace_claims() {
    const SOURCE: &str = r"namespace legacy { namespace a {
    enum class C { x, y };
    template <class T> struct CT { T v{}; };
    template <class T> using AT = CT<T>;
    template <class T> inline T vt = T(3);
    struct S { int k = 1; };
    inline bool operator==(S, S) { return true; }
    inline bool operator==(S, int) { return false; }
} }
namespace client {
    using namespace legacy::a;
    using legacy::a::CT;
    using legacy::a::AT;
    using legacy::a::vt;
    using legacy::a::operator==;
    using enum legacy::a::C;
    inline int h() {
        using namespace legacy;
        using namespace legacy::a;
        AT<int> a0; CT<int> c0; S s;
        return a0.v + c0.v + vt<int> + int(x) + (s == s) + (s == 1);
    }
}
int main() { return client::h(); }
";
    let s = one("wp469-directives", &[("a.cpp", SOURCE)], None, "");
    let d = dump(&s);
    for text in ["legacy::a::CT", "legacy::a::AT", "legacy::a::vt", "legacy::a::C"] {
        let c = s.claim("a.cpp", text);
        assert_eq!(c.stance, Stance::Replace, "{text}: {c:?}\n{d}");
        assert_eq!(c.anchor_keyed, Some(true), "{text}: {c:?}\n{d}");
    }

    // Locate the directive tokens separately from the namespace opening,
    // which also has a replacement claim over the text `legacy`.
    let directives: Vec<_> = SOURCE.match_indices("using namespace ").collect();
    assert_eq!(directives.len(), 3);
    for ((start, prefix), (line, target)) in
        directives.into_iter().zip([(11, "legacy::a"), (18, "legacy"), (19, "legacy::a")])
    {
        assert_eq!(s.row(line, target).role, "using-directive", "{d}");
        let lo = (start + prefix.len()) as u64;
        let claims: Vec<_> = s.claims().iter().filter(|c| c.lo == lo).collect();
        if target == "legacy" {
            // A bare namespace terminal has a prefix row but no claim.
            assert!(claims.is_empty(), "{claims:?}\n{d}");
        } else {
            // At either scope only the root qualifier changes, without a key.
            let [c] = claims.as_slice() else { panic!("{claims:?}\n{d}") };
            assert_eq!(c.text, "legacy", "{c:?}\n{d}");
            assert_eq!(c.stance, Stance::Replace, "{c:?}\n{d}");
            assert_eq!(c.image, "acme", "{c:?}\n{d}");
            assert_eq!(c.anchor_keyed, Some(false), "{c:?}\n{d}");
        }
    }
}

/// WP-973 (`spec/landed/migrate/WP-973.md` §1) and WP-1038: the bare callee of a dependent call,
/// with template arguments or without, has a path when it stands in text that moves, and what its
/// definition found needs one and is in one namespace on one side. No other call has it, and the
/// row stays class A without a site.
#[test]
fn wp973_only_the_bare_template_id_of_a_moved_dependent_call_has_a_path() {
    let lib = "namespace legacy {\n\
        struct Nano {};\n\
        template <class A> long conv(long v) { return v; }\n\
        inline long same(long v) { return v; }\n\
        template <class A> long both(long v) { return v; }\n\
        namespace two { template <class A> long both(char *) { return 0; } }\n\
        using namespace two;\n\
        template <class A> long sides(long v) { return v; }\n\
        }\n\
        namespace other { struct Tag {}; template <class A> long only(Tag) { return 0; } }\n";
    let main = "#include \"dep/lib.h\"\n\
        #define SAME(x) x\n\
        #define BODY(v) conv<Nano>(v)\n\
        namespace legacy { template <class A> long sides(char *) { return 0; }\n\
        namespace proj { template <class A> long mine(long v) { return v; }\n\
        template <class T> long bare(T v) { return conv<Nano>(v); }\n\
        template <class T> long plain(T v) { return same(v); }\n\
        template <class T> long path(T v) { return legacy::conv<Nano>(v); }\n\
        template <class T> long paren(T v) { return (conv<Nano>)(v); }\n\
        template <class T> long split(T v) { return both<Nano>(v); }\n\
        template <class T> long halves(T v) { return sides<Nano>(v); }\n\
        template <class T> long keeps(T v) { return mine<Nano>(v); }\n\
        template <class T> long argument(T v) { return SAME(conv<Nano>(v)); }\n\
        template <class T> long body(T v) { return BODY(v); }\n\
        inline long known(long v) { return conv<Nano>(v); }\n\
        inline long adl(other::Tag v) { return only<Nano>(v); }\n\
        } }\n\
        namespace client { using legacy::conv; using legacy::Nano;\n\
        template <class T> long stays(T v) { return conv<Nano>(v); }\n\
        }\n\
        namespace legacy { template <class A> long goes(long v) { return v; }\n\
        template <class T> long stays(T v) { return goes<int>(v); }\n\
        namespace proj { template <class T> long idle(T v) { return same(v); }\n\
        inline long uses(long v) { return plain(v); }\n\
        } }\n";
    let case = Case {
        name: "wp973-callees",
        files: &[("dep/lib.h", lib), ("a.cpp", main)],
        readonly: Some("dep"),
        policy: "stay legacy::stays\n",
        mains: &["a.cpp"],
        patch_a: None,
        from: "legacy",
        plants: &[],
        wraps: Wraps::Wired,
        whole: false,
        decline: &[],
    };
    let s = run_planned(&case, false, &[], true).pop().unwrap();
    let d = dump(&s);
    let paths = s.rows.iter().filter(|r| r.class == RowClass::A && r.template_id);
    let paths = paths.filter(|r| r.proposal_text.starts_with("spell"));
    let lines: Vec<_> = paths.map(|r| r.line).collect();
    // A plain name has one only where an instance needs it: `idle` has none.
    assert_eq!(lines, [6, 7], "{d}");
    let row = s.row(23, "same");
    assert_eq!((row.class, row.template_id), (RowClass::A, false), "{d}");
    // The text that stays has a path into the new namespace, and keeps the name.
    let row = s.row(22, "goes");
    assert_eq!((row.class, row.proposal_text.as_str()), (RowClass::A, "spell_m"), "{d}");
    let row = s.row(6, "conv");
    assert_eq!((row.class, row.proposal_text.as_str()), (RowClass::A, "spell_s"), "{d}");
    assert!(!row.site, "{d}");
    // The other modes write nothing there.
    let at = main.find("return conv<Nano>").unwrap() as u64 + 7;
    assert!(s.claims().iter().all(|c| c.file != "a.cpp" || c.lo != at), "{d}");
}
