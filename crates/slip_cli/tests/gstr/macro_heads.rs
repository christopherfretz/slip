//! WP-385 (macro-viability design §3.4, package M-1): head obligations
//! end to end. A head site writes the namespace qualifier of a name in a
//! replacement list, and the name's anchor is made by `##` or delivered
//! from an argument; the edit respells the qualifier only, and the overlay
//! carries a head obligation: the end of the anchor's carrier and, per
//! anchor spelling, the entity it must denote.
//!
//! Verify-level pairs with hand-written edits, as in `macro_bodies.rs`: the
//! overlay is built with `slip_apply::build_into_with_obligations` from
//! explicit edits and head obligations in the pre-image, then each observer
//! is verified (`verify_job::verify`) and the run folded
//! (`slip_verify::run::Report`). The correct pairs are judged by clang 19
//! too: pre-image and post-image both compile, and run to exit 0.
//!
//! What the tests pin (`spec/landed/verify/WP-385.md`):
//!
//! - the p1 shape (`X86TargetParser`: a pasted anchor, a forwarding
//!   default) and the p2 shape (`VPIntrinsics.def` read under several
//!   definitions, the anchor an argument) hold, and the run verifies;
//! - a wrong replacement fails for exactly the identifiers it breaks, and
//!   an anchor no member names fails;
//! - a definition never expanded leaves its obligation unseen, and the run
//!   is not verified;
//! - two expansions of one head, one resolving to another overload: the
//!   obligation fails (each alone: the one holds, the other fails);
//! - a member one observer leaves incomplete (an expansion only
//!   stringised) is unseen over the run, though another observer holds it.

use super::*;
use slip_verify::spelling::Outcome;

/// A head obligation of a test: `(file, marker, members)`, the end of the
/// first `marker` in the file's pre-image, each member `(spelling, display
/// name of the pre-image entity)`.
type TestHead<'a> = (&'a str, &'a str, &'a [(&'a str, &'a str)]);

/// A verified pair, folded into a one-round report.
struct HeadRun {
    fx: Fx,
    overlay: Overlay,
    shard: Shard,
    rep: Report,
}

/// Literal edits of `a.cpp` (`src`): every `llvm` as `mason`, except the
/// occurrences in `rooted` (each `(occurrence, replacement)`).
fn rename_llvm<'a>(src: &str, rooted: &[(usize, &str)]) -> Vec<(&'a str, usize, Vec<TestPiece>)> {
    (0..src.matches("llvm").count())
        .map(|i| {
            let to = rooted.iter().find(|r| r.0 == i).map_or("mason", |r| r.1);
            ("llvm", i, vec![TestPiece::Lit(to.to_owned())])
        })
        .collect()
}

/// [`run_edits`] with [`rename_llvm`]'s edits.
fn run(
    name: &str,
    files: &[(&str, &str)],
    rooted: &[(usize, &str)],
    heads: &[TestHead<'_>],
) -> HeadRun {
    run_edits(name, files, rename_llvm(files[0].1, rooted), heads)
}

/// Builds the fixture `files` (`a.cpp` the main file), maps it, builds the
/// overlay of the literal `edits` of `a.cpp` with `heads`, verifies and
/// folds. Declared: the namespace `llvm` renamed `mason`.
fn run_edits(
    name: &str,
    files: &[(&str, &str)],
    edits: Vec<(&str, usize, Vec<TestPiece>)>,
    heads: &[TestHead<'_>],
) -> HeadRun {
    run_declared(name, files, edits, heads, &ns_declared("mason", "llvm", vec![]))
}

/// [`run_edits`] under `declared`.
fn run_declared(
    name: &str,
    files: &[(&str, &str)],
    edits: Vec<(&str, usize, Vec<TestPiece>)>,
    heads: &[TestHead<'_>],
    declared: &Declared,
) -> HeadRun {
    let fx = Fx::new(&format!("wp385-{name}"), files);
    let o = fx.observer("a.cpp", &[], 0);
    let pre_id = fx.map_and_publish(&o).1;
    let heads: Vec<(&str, u64, Vec<HeadMember>)> = heads
        .iter()
        .map(|&(file, marker, members)| {
            let text = files.iter().find(|f| f.0 == file).expect("the file").1;
            let hi = (text.find(marker).expect("marker") + marker.len()) as u64;
            let members = members
                .iter()
                .map(|&(ident, entity)| HeadMember {
                    ident: ident.as_bytes().to_vec(),
                    key: fx.pre_key(&o, entity),
                })
                .collect();
            (file, hi, members)
        })
        .collect();
    let (overlay, ovly_id) = fx.build_overlay_with_heads(&[("a.cpp", edits)], vec![], &heads);
    let (shard, decl_id) = fx.verify_overlay(&o, ovly_id, &overlay, declared.clone());
    let rep = fx.fold_overlay(ovly_id, &overlay, declared, decl_id, false, &[(&o, &shard, pre_id)]);
    HeadRun { fx, overlay, shard, rep }
}

impl HeadRun {
    /// The shard's section 26 as `(seen, held, failed)` counts.
    fn section(&self) -> (u64, u64, u64) {
        let sp = self
            .shard
            .spellings
            .as_ref()
            .unwrap_or_else(|| panic!("no spellings: {:?}", self.shard.outcome));
        (sp.seen, sp.held.iter().map(|h| h.count).sum(), sp.failed.len() as u64)
    }

    /// The run's outcome of every obligation: `P` passed, `F` denotes
    /// another entity, `U` unseen.
    fn outcomes(&self) -> String {
        self.rep
            .spellings()
            .iter()
            .map(|o| match o {
                Outcome::Passed { .. } => 'P',
                Outcome::DenotesOther { .. } => 'F',
                Outcome::Unseen => 'U',
            })
            .collect()
    }

    fn verdict(&self) -> VerdictKind {
        self.shard
            .verdict
            .as_ref()
            .unwrap_or_else(|| panic!("no verdict: {:?}", self.shard.outcome))
            .kind
    }

    /// The post-image of `a.cpp` as the overlay wrote it, and every other
    /// fixture file as it is.
    fn post_files(&self, files: &[(&str, &str)]) -> Vec<(String, Vec<u8>)> {
        files
            .iter()
            .map(|&(rel, text)| {
                let o = &self.overlay;
                let bytes = match o.find(&self.fx.path(rel)) {
                    Some(i) => self.fx.store.read_blob(&o.files[i].post.content).unwrap().unwrap(),
                    None => text.as_bytes().to_vec(),
                };
                (rel.to_owned(), bytes)
            })
            .collect()
    }
}

/// clang 19 on `files` (`a.cpp` the main file) in `dir`: compiles, links
/// and runs to exit 0.
fn clang_runs(dir: &Path, files: &[(String, Vec<u8>)]) {
    std::fs::create_dir_all(dir).unwrap();
    for (rel, bytes) in files {
        std::fs::write(dir.join(rel), bytes).unwrap();
    }
    let exe = dir.join("a.out");
    let out = oracle::oracle()
        .link()
        .args(["-std=c++20", "-w", "-o"])
        .arg(&exe)
        .arg(dir.join("a.cpp"))
        .output()
        .unwrap();
    assert!(out.status.success(), "clang 19: {}", String::from_utf8_lossy(&out.stderr));
    let status = proc::built(&exe).status().unwrap();
    assert!(status.success(), "the program clang built exits {status}");
}

/// clang 19 on the pre-image and the post-image of a run.
fn judged_by_clang(run: &HeadRun, files: &[(&str, &str)]) {
    let pre: Vec<(String, Vec<u8>)> =
        files.iter().map(|(r, t)| ((*r).to_owned(), t.as_bytes().to_vec())).collect();
    // Beside the fixture's subject tree, in its scratch directory.
    let base = run.fx.subject.parent().expect("the fixture's scratch directory");
    clang_runs(&base.join("clang-pre"), &pre);
    clang_runs(&base.join("clang-post"), &run.post_files(files));
}

// ---------------------------------------------------------------------------
// Proof p1: the qualifier written, the anchor pasted
// ---------------------------------------------------------------------------

const X86_DEF: &str = "\
#ifndef X86_FEATURE_COMPAT
#define X86_FEATURE_COMPAT(ENUM, STR, PRIORITY) X86_FEATURE(ENUM, STR)
#endif
#ifndef X86_FEATURE
#define X86_FEATURE(ENUM, STR)
#endif
X86_FEATURE_COMPAT(CMOV, \"cmov\", 0)
X86_FEATURE_COMPAT(AVX, \"avx\", 12)
X86_FEATURE(NF, \"nf\")
#undef X86_FEATURE_COMPAT
#undef X86_FEATURE
";

/// Proof p1 (`-DPRE`) with `:740`'s qualifier written `llvm::X86::`, and
/// a namespace `Y` that names `FEATURE_CMOV` (the same enumerator) and an
/// `FEATURE_AVX` of its own: the wrong replacement's target. Its seventh
/// `llvm` is `:740`'s qualifier.
const P1: &str = "\
namespace llvm { namespace X86 {
enum ProcessorFeatures {
#define X86_FEATURE(ENUM, STR) FEATURE_##ENUM,
#include \"x86.def\"
  CPU_FEATURE_MAX
};
} }
namespace llvm { namespace Y { using X86::FEATURE_CMOV; enum { FEATURE_AVX = 40 }; } }
namespace llvm { namespace X86 {
unsigned getFeaturePriority(llvm::X86::ProcessorFeatures F);
int parse(const char *s);
} }
using namespace llvm;
using namespace llvm::X86;
#define X86_FEATURE(ENUM, STR) constexpr int Feature##ENUM = {X86::FEATURE_##ENUM};
#include \"x86.def\"
int llvm::X86::parse(const char *s) {
  int r = 0;
#define X86_FEATURE_COMPAT(ENUM, STR, PRIORITY) if (s[0] == STR[0]) r += 1 + llvm::X86::FEATURE_##ENUM;
#include \"x86.def\"
  return r;
}
unsigned llvm::X86::getFeaturePriority(llvm::X86::ProcessorFeatures F) {
  switch (F) {
#define X86_FEATURE_COMPAT(ENUM, STR, PRIORITY) case X86::FEATURE_##ENUM: return PRIORITY;
#include \"x86.def\"
  default: return 99;
  }
}
int main() {
  int v = FeatureCMOV + 10 * FeatureAVX + 100 * FeatureNF
        + 1000 * X86::parse(\"avx\")
        + 10000 * (int)X86::getFeaturePriority(llvm::X86::FEATURE_AVX);
  return v == 122210 ? 0 : 1;
}
";

/// `:740`'s qualifier, the seventh `llvm` of [`P1`].
const AT_740_LLVM: usize = 7;
const AT_740: &str = "r += 1 + llvm::X86::FEATURE_##ENUM";
/// `:49`: no edit, its head is `X86::FEATURE_##ENUM` (relative).
const AT_49: &str = "= {X86::FEATURE_##ENUM";

const CMOV: (&str, &str) = ("FEATURE_CMOV", "llvm::X86::FEATURE_CMOV");
const AVX: (&str, &str) = ("FEATURE_AVX", "llvm::X86::FEATURE_AVX");
const NF: (&str, &str) = ("FEATURE_NF", "llvm::X86::FEATURE_NF");

fn p1_files() -> [(&'static str, &'static str); 2] {
    [("a.cpp", P1), ("x86.def", X86_DEF)]
}

#[test]
fn wp385_p1_qualifier_index_is_the_740_site() {
    let at = P1.match_indices("llvm").nth(AT_740_LLVM).unwrap().0;
    assert_eq!(&P1[at - 9..at + 4], "r += 1 + llvm");
}

/// p1, all moved and `:740`'s qualifier respelled `::mason::X86::`
/// (`-DMOVED -DQSITE`): its two expansions make `FEATURE_CMOV` and
/// `FEATURE_AVX`, `:49`'s three (two through the forwarding default) make
/// all three. Both hold, the run verifies, and clang 19 compiles and runs
/// the pre-image and the post-image.
#[test]
fn wp385_p1_head_sites_hold_and_verify() {
    let files = p1_files();
    let run = run(
        "p1",
        &files,
        &[(AT_740_LLVM, "::mason")],
        &[("a.cpp", AT_49, &[CMOV, AVX, NF]), ("a.cpp", AT_740, &[CMOV, AVX])],
    );
    assert_eq!(run.section(), (5, 5, 0));
    assert_eq!(run.outcomes(), "PPPPP");
    assert_eq!(run.verdict(), VerdictKind::Verified);
    assert_eq!(run.rep.verdict(), RunVerdict::Verified, "{}", run.rep.to_text());
    judged_by_clang(&run, &files);
}

/// A wrong replacement: `:740`'s qualifier respelled `::mason::Y::`.
/// `Y::FEATURE_CMOV` is the same enumerator, `Y::FEATURE_AVX` another
/// entity: exactly `FEATURE_AVX` fails (members ascend by spelling).
#[test]
fn wp385_p1_wrong_replacement_fails_exactly_what_it_breaks() {
    let run = run(
        "p1-wrong",
        &p1_files(),
        &[(AT_740_LLVM, "::mason")],
        &[("a.cpp", AT_740, &[CMOV, AVX])],
    );
    assert_eq!(run.outcomes(), "PP", "the right qualifier");
    // The same with `Y` for `X86` in the qualifier: one more literal edit.
    let at = P1.find(AT_740).unwrap() + "r += 1 + llvm::".len();
    let mut edits = rename_llvm(P1, &[(AT_740_LLVM, "::mason")]);
    edits.push(("X86", P1[..at].matches("X86").count(), vec![TestPiece::Lit("Y".to_owned())]));
    let wrong = run_edits("p1-wrong-y", &p1_files(), edits, &[("a.cpp", AT_740, &[CMOV, AVX])]);
    assert_eq!(wrong.section(), (2, 1, 1));
    assert_eq!(wrong.outcomes(), "FP", "FEATURE_AVX fails, FEATURE_CMOV holds");
    assert_ne!(wrong.rep.verdict(), RunVerdict::Verified);
    let text = wrong.rep.to_text();
    assert!(text.contains("head FEATURE_AVX"), "{text}");
}

/// An anchor no member names fails the whole obligation: `:740` also
/// makes `FEATURE_AVX`, which the obligation does not list.
#[test]
fn wp385_p1_anchor_with_no_member_fails() {
    let run = run(
        "p1-no-member",
        &p1_files(),
        &[(AT_740_LLVM, "::mason")],
        &[("a.cpp", AT_740, &[CMOV])],
    );
    assert_eq!(run.section(), (1, 0, 1));
    assert_eq!(run.outcomes(), "F");
    assert_ne!(run.rep.verdict(), RunVerdict::Verified);
}

// ---------------------------------------------------------------------------
// Proof p2: one list under several definitions, the anchor an argument
// ---------------------------------------------------------------------------

const VP_DEF: &str = "\
#ifndef BEGIN_REGISTER_VP_INTRINSIC
#define BEGIN_REGISTER_VP_INTRINSIC(VPID, MASKPOS, EVLPOS)
#endif
BEGIN_REGISTER_VP_INTRINSIC(vp_add, 2, 3)
BEGIN_REGISTER_VP_INTRINSIC(vp_sub, 2, 3)
#undef BEGIN_REGISTER_VP_INTRINSIC
";

/// Proof p2 (`-DPRE`) with each includer's qualifier written
/// `llvm::Intrinsic::`; one definition stringises the argument too. The
/// `.def` is not edited.
const P2: &str = "\
namespace llvm { namespace Intrinsic {
enum ID : unsigned {
  not_intrinsic = 0,
#define BEGIN_REGISTER_VP_INTRINSIC(VPID, MASKPOS, EVLPOS) VPID,
#include \"vp.def\"
};
} }
namespace llvm {
namespace Intrinsic { inline int vp_add_marker() { return 7; } }
int maskPos(llvm::Intrinsic::ID id);
const char *name(llvm::Intrinsic::ID id);
}
using namespace llvm;
int llvm::maskPos(llvm::Intrinsic::ID id) {
  switch (id) {
#define BEGIN_REGISTER_VP_INTRINSIC(VPID, MASKPOS, EVLPOS) case llvm::Intrinsic::VPID: return MASKPOS;
#include \"vp.def\"
  default: return -1;
  }
}
const char *llvm::name(llvm::Intrinsic::ID id) {
  switch (id) {
#define BEGIN_REGISTER_VP_INTRINSIC(VPID, MASKPOS, EVLPOS) case llvm::Intrinsic::VPID: return #VPID;
#include \"vp.def\"
  default: return \"\";
  }
}
int main() {
  using llvm::Intrinsic::vp_sub;
  return maskPos(vp_sub) == 2 && name(vp_sub)[3] == 's' ? 0 : 1;
}
";

const MASK: &str = "case llvm::Intrinsic::VPID: return MASKPOS;";
const NAME: &str = "case llvm::Intrinsic::VPID: return #VPID;";
const ADD: (&str, &str) = ("vp_add", "llvm::Intrinsic::vp_add");
const SUB: (&str, &str) = ("vp_sub", "llvm::Intrinsic::vp_sub");

/// The marker ending at `::VPID` in the definition `def`.
fn vpid_end(def: &str) -> String {
    let at = P2.find(def).unwrap() + "case llvm::Intrinsic::VPID".len();
    P2[..at].to_owned()
}

/// p2, all moved and both includers' qualifiers respelled
/// `::mason::Intrinsic::` (the `.def` not edited): each definition is its
/// own head obligation, both hold, the run verifies, and clang 19 compiles
/// and runs both images.
#[test]
fn wp385_p2_each_definition_holds_and_verifies() {
    let files = [("a.cpp", P2), ("vp.def", VP_DEF)];
    let mask = vpid_end(MASK);
    let name = vpid_end(NAME);
    let rooted: Vec<(usize, &str)> = P2
        .match_indices("llvm::Intrinsic::VPID")
        .map(|(at, _)| (P2[..at].matches("llvm").count(), "::mason"))
        .collect();
    assert_eq!(rooted.len(), 2);
    let run =
        run("p2", &files, &rooted, &[("a.cpp", &mask, &[ADD, SUB]), ("a.cpp", &name, &[ADD, SUB])]);
    assert_eq!(run.section(), (4, 4, 0));
    assert_eq!(run.outcomes(), "PPPP");
    assert_eq!(run.rep.verdict(), RunVerdict::Verified, "{}", run.rep.to_text());
    judged_by_clang(&run, &files);
}

// ---------------------------------------------------------------------------
// Unseen stays unseen
// ---------------------------------------------------------------------------

/// A definition never expanded gives its obligation no answer: section 26
/// counts it seen and neither held nor failed, the run's outcome is
/// `unseen`, and the run is not verified.
#[test]
fn wp385_unexpanded_head_stays_unseen() {
    let src = "namespace llvm { enum E { FEATURE_AVX }; }\n\
               #define F(E) llvm::FEATURE_##E\n\
               int main() { return llvm::FEATURE_AVX; }\n";
    let run = run(
        "unseen",
        &[("a.cpp", src)],
        &[(1, "::mason")],
        &[("a.cpp", "FEATURE_##E", &[("FEATURE_AVX", "llvm::FEATURE_AVX")])],
    );
    assert_eq!(run.section(), (1, 0, 0));
    assert_eq!(run.outcomes(), "U");
    assert_ne!(run.rep.verdict(), RunVerdict::Verified);
}

// ---------------------------------------------------------------------------
// The review's attack: two expansions of one head
// ---------------------------------------------------------------------------

/// `CALL(x, c)` in `a`, with an `int`, calls `f_x(int)` wherever it is; in
/// `b`, with a `char` after `llvm::f_x(char)` is declared, `f_x(char)`. The
/// obligation says `f_x` is `f_x(int)`: `a`'s expansion alone holds, `b`'s
/// alone fails, and both fail in either order (in `ba` the failing answer
/// comes first, the holding one after). Both images are the same program under the
/// rename, so the obligation alone stands between the claim and a pass.
#[test]
fn wp385_two_expansions_one_resolving_elsewhere_fails() {
    let head = "namespace llvm { int f_x(int); }\n#define CALL(N, v) llvm::f_##N(v)\n";
    let later = "namespace llvm { int f_x(char); }\n";
    let a = "int a(int c) { return CALL(x, c); }\n";
    let b = "int b(char c) { return CALL(x, c); }\n";
    let cases = [
        ("a", format!("{head}{a}{later}"), "P"),
        ("b", format!("{head}{later}{b}"), "F"),
        ("ab", format!("{head}{a}{later}{b}"), "F"),
        ("ba", format!("{head}{later}{b}{a}"), "F"),
    ];
    for (tag, src, want) in &cases {
        let run = run(
            &format!("attack-{tag}"),
            &[("a.cpp", src)],
            &[(1, "::mason")],
            &[("a.cpp", "f_##N", &[("f_x", "llvm::f_x(int)")])],
        );
        assert_eq!(run.outcomes(), *want, "{tag}: {}", run.rep.to_text());
        assert_eq!(run.rep.verdict() == RunVerdict::Verified, *want == "P", "{tag}");
    }
}

// ---------------------------------------------------------------------------
// The record under a head obligation alone
// ---------------------------------------------------------------------------

/// No rule: the qualifier respelled rooted, the same namespace. Nothing but
/// the head obligation asks for Kiln's preprocessing record, and the
/// observer reads it: the members hold and the run verifies.
#[test]
fn wp385_head_obligation_alone_reads_the_record() {
    let src = "namespace llvm { enum E { FEATURE_AVX, FEATURE_CMOV }; }\n\
               #define F(E) llvm::FEATURE_##E\n\
               int main() { return F(AVX) + F(CMOV); }\n";
    let none = Declared::new(vec![], vec![], vec![], vec![]).unwrap();
    let members = [("FEATURE_AVX", "llvm::FEATURE_AVX"), ("FEATURE_CMOV", "llvm::FEATURE_CMOV")];
    let run = run_declared(
        "alone",
        &[("a.cpp", src)],
        vec![("llvm", 1, lit("::llvm"))],
        &[("a.cpp", "FEATURE_##E", &members)],
        &none,
    );
    assert_eq!(run.section(), (2, 2, 0));
    assert_eq!(run.outcomes(), "PP");
    assert_eq!(run.rep.verdict(), RunVerdict::Verified, "{}", run.rep.to_text());
}

// ---------------------------------------------------------------------------
// Review round 1, F2: a member left incomplete in one observer is unseen
// over the run, whatever another observer held.
// ---------------------------------------------------------------------------

const FOLD_H: &str = "\
#pragma once
namespace llvm { namespace X86 { enum F { FEATURE_AVX = 3 }; } }
#define F(E) ::llvm::X86::FEATURE_##E
#define STR(x) #x
#define STR2(x) STR(x)
";
/// One plain expansion: holds, complete.
const FOLD_A: &str = "#include \"h.h\"\nint main() { return F(AVX) == 3 ? 0 : 1; }\n";
/// One plain expansion and one only stringised, read at run time.
const FOLD_B: &str = "#include \"h.h\"\n\
int g() { return F(AVX); }\n\
const char *s = STR2(F(AVX));\n\
int main() { return g() == 3 && s[2] == 'l' ? 0 : 1; }\n";

/// Verifies the observers `mains` over one overlay of `h.h` (every `llvm`
/// respelled `mason`) with one head obligation at `FEATURE_##E`, and folds
/// them: each member's outcome as a letter (`P` passed, `F` failed, `U`
/// unseen), the run's verdict, and each shard's verdict and section.
fn fold_observers(name: &str, mains: &[&str]) -> (String, RunVerdict, Vec<String>) {
    let files = [("h.h", FOLD_H), ("a.cpp", FOLD_A), ("b.cpp", FOLD_B)];
    let fx = Fx::new(&format!("wp385-head-fold-{name}"), &files);
    let obs: Vec<Observer> = mains.iter().map(|m| fx.observer(m, &[], 0)).collect();
    let pres: Vec<Digest> = obs.iter().map(|o| fx.map_and_publish(o).1).collect();
    let hi = (FOLD_H.find("FEATURE_##E").unwrap() + "FEATURE_##E".len()) as u64;
    let key = fx.pre_key(&obs[0], "llvm::X86::FEATURE_AVX");
    let members = vec![HeadMember { ident: b"FEATURE_AVX".to_vec(), key }];
    let edits: Vec<(&str, usize, Vec<TestPiece>)> =
        (0..FOLD_H.matches("llvm").count()).map(|i| ("llvm", i, lit("mason"))).collect();
    let (overlay, ovly_id) =
        fx.build_overlay_with_heads(&[("h.h", edits)], vec![], &[("h.h", hi, members)]);
    let declared = ns_declared("mason", "llvm", vec![]);
    let mut shards = Vec::new();
    let mut decl_id = Digest([0; 32]);
    for o in &obs {
        let (s, d) = fx.verify_overlay(o, ovly_id, &overlay, declared.clone());
        decl_id = d;
        shards.push(s);
    }
    let kinds: Vec<String> = shards
        .iter()
        .map(|s| format!("{:?} {:?}", s.verdict.as_ref().map(|v| v.kind), s.spellings))
        .collect();
    let list: Vec<(&Observer, &Shard, Digest)> =
        obs.iter().zip(&shards).zip(&pres).map(|((o, s), p)| (o, s, *p)).collect();
    let rep = fx.fold_overlay(ovly_id, &overlay, &declared, decl_id, false, &list);
    let letters = rep
        .spellings()
        .iter()
        .map(|o| match o {
            Outcome::Passed { .. } => 'P',
            Outcome::DenotesOther { .. } => 'F',
            Outcome::Unseen => 'U',
        })
        .collect();
    (letters, rep.verdict(), kinds)
}

/// `a` alone: the member holds and the run verifies. `b` alone: one of its
/// expansions is only stringised, so the member is incomplete (section 50
/// lists it), unseen over the run. Both: `a`'s hold does not cover `b`'s
/// unanswered expansion, so the member is unseen
/// (`spec/landed/verify/WP-385.md` §5), not passed; `b`'s changed string
/// literal also rejects the run.
#[test]
fn wp385_a_member_left_incomplete_in_one_observer_is_unseen() {
    let a = fold_observers("a", &["a.cpp"]);
    assert_eq!(a.0, "P", "a alone holds: {:?}", a.2);
    assert_eq!(a.1, RunVerdict::Verified, "{:?}", a.2);
    let b = fold_observers("b", &["b.cpp"]);
    assert_eq!(b.0, "U", "b alone: incomplete, unseen: {:?}", b.2);
    assert!(b.2[0].contains("incomplete: [0]"), "{:?}", b.2);
    for mains in [["a.cpp", "b.cpp"], ["b.cpp", "a.cpp"]] {
        let ab = fold_observers(&mains.join("-"), &mains);
        assert_eq!(ab.0, "U", "{mains:?}: incomplete in b, held in a: {:?}", ab.2);
        assert_ne!(ab.1, RunVerdict::Verified, "{mains:?}");
    }
}
