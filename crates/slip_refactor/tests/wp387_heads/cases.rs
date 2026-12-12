//! WP-387 (design macro-viability §3.1, §3.2, §3.5; package M-2): head
//! sites. A name whose anchor is an argument used in a replacement list or a
//! `##` result, its namespace qualifier written in that list, is edited in
//! its qualifier only (H2), rooted, when every landing of the qualifier's
//! bytes wants one spelling (H3), Kiln's fates of the head tokens admit the
//! write (H4) and no inserted identifier is a parameter or a macro name (H5).
//! The overlay carries the site's head obligation (`spec/landed/verify/WP-385.md`).
//!
//! Two layers, `spec/landed/migrate/WP-387.md`:
//!
//! - every proof line of p1, p2, p6a and p6b (the design's `run.sh`), the
//!   proof sources as the design wrote them (`proofs/`), judged by clang 19;
//! - the engine on each proof's source in `legacy` (to `acme`): the edit it
//!   writes or the refusal and pins it gives, judged by clang 19 and, on the
//!   verify target, by `slip verify`.

use super::*;

/// The design's proof sources (`docs/design/notes/macro-viability-cxx/`).
const PROOFS: [(&str, &str); 6] = [
    ("p1_q_pasted.cpp", include_str!("proofs/p1_q_pasted.cpp")),
    ("x86.def", include_str!("proofs/x86.def")),
    ("p2_xmacro_def.cpp", include_str!("proofs/p2_xmacro_def.cpp")),
    ("vp.def", include_str!("proofs/vp.def")),
    ("vp_arg_edited.def", include_str!("proofs/vp_arg_edited.def")),
    ("p6_refuse.cpp", include_str!("proofs/p6_refuse.cpp")),
];

/// One proof line (`run.sh`'s `c`): clang 19 (`-std=c++20 -w`) on `main`
/// with `defines`, and the program it builds run. `Ok(())`: compiles and
/// exits 0; `Err(msg)`: ill-formed, the first error's text starting `msg`.
fn proof_line(tag: &str, main: &str, defines: &[&str], want: Result<(), &str>) {
    let root = test_root(tag);
    for (rel, text) in PROOFS {
        std::fs::write(root.join(rel), text).unwrap();
    }
    let exe = root.join("a.out");
    let out = oracle::oracle()
        .link()
        .args(["-std=c++20", "-w"])
        .args(defines.iter().map(|d| format!("-D{d}")))
        .arg("-o")
        .arg(&exe)
        .arg(root.join(main))
        .output()
        .expect("run clang++");
    let err = String::from_utf8_lossy(&out.stderr);
    match want {
        Ok(()) => {
            assert!(out.status.success(), "{tag}: clang 19: {err}");
            let status = proc::built(&exe).status().unwrap();
            assert!(status.success(), "{tag}: exits {status}");
        }
        Err(msg) => {
            assert!(!out.status.success(), "{tag}: compiles");
            let first = err.lines().find_map(|l| l.split_once("error: ")).map(|(_, m)| m);
            assert!(first.is_some_and(|m| m.starts_with(msg)), "{tag}: {err}");
        }
    }
}

/// p1: the qualifier written in a replacement list, the anchor pasted
/// (`X86TargetParser.cpp:740`, `:49`, `:772`). Respelling the qualifier,
/// rooted, compiles in both images; leaving it fails in both.
#[test]
fn wp387_proof_p1_lines() {
    let p = "p1_q_pasted.cpp";
    proof_line("wp387_p1_pre", p, &["PRE"], Ok(()));
    proof_line("wp387_p1_moved", p, &["MOVED"], Err("use of undeclared identifier 'llvm'"));
    proof_line("wp387_p1_moved_q", p, &["MOVED", "QSITE"], Ok(()));
    proof_line(
        "wp387_p1_twoview",
        p,
        &["TWOVIEW"],
        Err("no member named 'FEATURE_CMOV' in namespace 'mason::X86'"),
    );
    proof_line("wp387_p1_twoview_q", p, &["TWOVIEW", "QSITE"], Ok(()));
}

/// p2: one `.def` list under several definitions (`VPIntrinsics.def`). Each
/// includer's qualifier respelled compiles; the list's arguments respelled
/// break the definition that declares them (§3.2 D2).
#[test]
fn wp387_proof_p2_lines() {
    let p = "p2_xmacro_def.cpp";
    proof_line("wp387_p2_pre", p, &["PRE"], Ok(()));
    proof_line(
        "wp387_p2_twoview",
        p,
        &["TWOVIEW"],
        Err("no member named 'vp_add' in namespace 'mason::Intrinsic'"),
    );
    proof_line("wp387_p2_twoview_q", p, &["TWOVIEW", "QSITE"], Ok(()));
    proof_line("wp387_p2_argedit", p, &["TWOVIEW", "ARGEDIT"], Err("expected identifier"));
}

/// p6a: one written qualifier whose landings need two heads. No one text
/// serves both (`family_split`); the family pinned together, or moved
/// together and respelled, compiles.
#[test]
fn wp387_proof_p6a_lines() {
    let p = "p6_refuse.cpp";
    proof_line(
        "wp387_p6a_split",
        p,
        &["SPLIT"],
        Err("no member named 'get_B' in namespace 'llvm::X86'"),
    );
    proof_line(
        "wp387_p6a_split_mason",
        p,
        &["SPLIT", "BODY_MASON"],
        Err("no member named 'get_A' in namespace 'mason::X86'"),
    );
    proof_line(
        "wp387_p6a_split_unrooted",
        p,
        &["SPLIT", "BODY_UNROOTED"],
        Err("reference to 'X86' is ambiguous"),
    );
    proof_line("wp387_p6a_together", p, &["TOGETHER"], Ok(()));
    proof_line("wp387_p6a_moved", p, &["TOGETHER_MOVED", "BODY_MASON"], Ok(()));
}

/// p6b: the root itself an argument also pasted into a declared name.
/// Respelling the argument renames the declaration (R1: refuse-only).
#[test]
fn wp387_proof_p6b_lines() {
    let p = "p6_refuse.cpp";
    proof_line("wp387_p6b_root_arg", p, &["ROOT_ARG"], Ok(()));
    proof_line(
        "wp387_p6b_arg_edited",
        p,
        &["ROOT_ARG", "ARG_EDITED"],
        Err("use of undeclared identifier 'llvm_Foo_reg'"),
    );
}

/// `x86.def`, the shape of `llvm/TargetParser/X86TargetParser.def`.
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

/// Proof p1 (`-DPRE`) on `legacy`, two changes for the engine: the enum's
/// enumerators are written in plain text (an `#include` inside the
/// namespace makes Kiln refuse the movers' counterfactual view,
/// `NotPlainText`, for every relative `X86::` alike), and a stayer `stays`
/// keeps `using namespace legacy` pairable (a nominee with no stayer is
/// refused `directive_visibility_unknown`, the directive rule).
const P1: &str = "\
namespace legacy { namespace X86 {
enum ProcessorFeatures { FEATURE_CMOV, FEATURE_AVX, FEATURE_NF, CPU_FEATURE_MAX };
} }
namespace legacy { namespace X86 {
unsigned getFeaturePriority(legacy::X86::ProcessorFeatures F);
int parse(const char *s);
} }
namespace legacy { inline int stays() { return 0; } }
using namespace legacy;
#define X86_FEATURE(ENUM, STR) constexpr int Feature##ENUM = {X86::FEATURE_##ENUM};
#include \"x86.def\"
int legacy::X86::parse(const char *s) {
  int r = 0;
#define X86_FEATURE_COMPAT(ENUM, STR, PRIORITY) if (s[0] == STR[0]) r += 1 + legacy::X86::FEATURE_##ENUM;
#include \"x86.def\"
  return r;
}
unsigned legacy::X86::getFeaturePriority(legacy::X86::ProcessorFeatures F) {
  switch (F) {
#define X86_FEATURE_COMPAT(ENUM, STR, PRIORITY) case X86::FEATURE_##ENUM: return PRIORITY;
#include \"x86.def\"
  default: return 99;
  }
}
int main() {
  int v = FeatureCMOV + 10 * FeatureAVX + 100 * FeatureNF
        + 1000 * X86::parse(\"avx\")
        + 10000 * (int)X86::getFeaturePriority(legacy::X86::FEATURE_AVX);
  return v == 122210 ? 0 : 1;
}
";

/// The engine refuses with `reason`, a refusal noted with `cause` and
/// counted `m4.rq.<stage>.<cause>` once, pinned by the subject `pin` alone;
/// every file as written.
fn assert_refused_cause(tag: &str, done: &Done, reason: &str, counter: &str, pin: &str) {
    let e = engine(done);
    let img = t1_images(done);
    assert!(
        !e.accepted && e.refusals.iter().any(|r| r.split(' ').next() == Some(reason)),
        "{tag}: want `{reason}`: {:?}\n{img}",
        e.refusals
    );
    let pinned: BTreeSet<&str> = e
        .refusals
        .iter()
        .zip(&e.refusal_subjects)
        .filter(|(r, _)| r.split(' ').next() == Some(reason))
        .map(|(_, s)| s.as_str())
        .collect();
    assert_eq!(pinned, BTreeSet::from([pin]), "{tag}: {:?}\n{img}", e.refusals);
    assert_eq!(t1_count(done, counter), 1, "{tag}: {:?}\n{img}", e.counters);
    for (rel, pre, _) in &done.fx.sources {
        assert_eq!(&engine_text(done, rel), pre, "{tag}: {rel} written");
    }
}

/// p1 `-DMOVED -DQSITE` on the engine: everything moves. `:740`'s qualifier
/// `legacy::X86` is respelled `::acme::X86` (H2), its anchor's paste
/// untouched; `:49`'s and `:772`'s relative `X86::` keep (each landing's P0
/// keeps); the list is not edited (§3.2 D2). Clang and verify accept it.
#[test]
fn wp387_p1_moved_respells_the_head() {
    let files = [("x86.def", X86_DEF), ("m.cpp", P1)];
    let done = converge("wp387_p1_moved", &files, &one("m.cpp"), "stay legacy::stays\n");
    assert_t1_verified("wp387_p1_moved", &done, &["m.cpp"]);
    assert_t2_line(
        &done,
        "m.cpp",
        "#define X86_FEATURE_COMPAT(ENUM, STR, PRIORITY) if (s[0] == STR[0]) r += 1 + ::acme::X86::FEATURE_##ENUM;",
    );
    assert_t2_line(
        &done,
        "m.cpp",
        "#define X86_FEATURE(ENUM, STR) constexpr int Feature##ENUM = {X86::FEATURE_##ENUM};",
    );
    assert_eq!(engine_text(&done, "x86.def"), X86_DEF);
    assert_eq!(t1_count(&done, "m4.rq.head.written"), 1);
    assert!(t1_count(&done, "m4.rq.head.sites") >= 3);
}

/// p1 `-DTWOVIEW -DQSITE` on the engine: the enum stays in `legacy::X86`
/// (pinned) with `getFeaturePriority` (K6a), `parse` moves, and the file
/// scope now sees `acme::X86` beside `legacy::X86` through the paired
/// directive. `:49`'s relative head would be ambiguous: it is respelled
/// `::legacy::X86` (H2), both landings agreeing (H3). `:740`'s rooted head
/// and `:772`'s (inside a stayer) keep; the list is not edited.
#[test]
fn wp387_p1_twoview_roots_the_heads() {
    let files = [("x86.def", X86_DEF), ("m.cpp", P1)];
    let policy = "stay legacy::X86::ProcessorFeatures\nstay legacy::stays\n";
    let done = converge("wp387_p1_twoview", &files, &one("m.cpp"), policy);
    assert_t1_verified("wp387_p1_twoview", &done, &["m.cpp"]);
    for want in [
        "#define X86_FEATURE(ENUM, STR) constexpr int Feature##ENUM = {::legacy::X86::FEATURE_##ENUM};",
        "#define X86_FEATURE_COMPAT(ENUM, STR, PRIORITY) if (s[0] == STR[0]) r += 1 + legacy::X86::FEATURE_##ENUM;",
        "#define X86_FEATURE_COMPAT(ENUM, STR, PRIORITY) case X86::FEATURE_##ENUM: return PRIORITY;",
    ] {
        assert_t2_line(&done, "m.cpp", want);
    }
    assert_eq!(engine_text(&done, "x86.def"), X86_DEF);
    assert_eq!(t1_count(&done, "m4.rq.head.written"), 1);
}

/// `vp.def`, the shape of `llvm/IR/VPIntrinsics.def` (proof p2).
const VP_DEF: &str = include_str!("proofs/vp.def");

/// Proof p2 (`-DPRE`) on `legacy`: one list read under four definitions,
/// the anchor an argument.
const P2: &str = "\
namespace legacy { namespace Intrinsic {
enum ID : unsigned {
  not_intrinsic = 0,
#define BEGIN_REGISTER_VP_INTRINSIC(VPID, MASKPOS, EVLPOS) VPID,
#include \"vp.def\"
};
} }
namespace legacy {
namespace Intrinsic { inline int vp_add_marker() { return 7; } }
namespace Instruction { enum Ops { Add = 13, Sub = 15 }; }
int maskPos(legacy::Intrinsic::ID id);
int opcode(legacy::Intrinsic::ID id);
const char *name(legacy::Intrinsic::ID id);
}
using namespace legacy;
int legacy::maskPos(legacy::Intrinsic::ID id) {
  switch (id) {
#define BEGIN_REGISTER_VP_INTRINSIC(VPID, MASKPOS, EVLPOS) case Intrinsic::VPID: return MASKPOS;
#include \"vp.def\"
  default: return -1;
  }
}
int legacy::opcode(legacy::Intrinsic::ID id) {
  switch (id) {
#define BEGIN_REGISTER_VP_INTRINSIC(VPID, MASKPOS, EVLPOS) case Intrinsic::VPID:
#define VP_PROPERTY_FUNCTIONAL_OPC(OPC) return Instruction::OPC;
#define END_REGISTER_VP_INTRINSIC(VPID) break;
#include \"vp.def\"
  default: break;
  }
  return -1;
}
const char *legacy::name(legacy::Intrinsic::ID id) {
  switch (id) {
#define BEGIN_REGISTER_VP_INTRINSIC(VPID, MASKPOS, EVLPOS) case Intrinsic::VPID: return #VPID;
#include \"vp.def\"
  default: return \"\";
  }
}
int main() {
  using legacy::Intrinsic::vp_sub;
  return maskPos(vp_sub) == 2 && opcode(vp_sub) == 15 && name(vp_sub)[3] == 's' && name(vp_sub)[0] == 'v' ? 0 : 1;
}
";

/// p2 `-DTWOVIEW -DQSITE` on the engine: the enum `Intrinsic::ID` stays
/// (pinned), its users move, and `acme::Intrinsic` is a second view. Each
/// includer's `#define` is its own site (§3.2 D1), respelled
/// `::legacy::Intrinsic` in its replacement list; the list is not edited
/// (D2), and `#VPID` (the anchor's stringized copy) changes nothing.
#[test]
fn wp387_p2_each_definition_its_own_site() {
    let files = [("vp.def", VP_DEF), ("m.cpp", P2)];
    let policy = "stay legacy::Intrinsic::ID\n";
    let done = converge("wp387_p2_twoview", &files, &one("m.cpp"), policy);
    assert_t1_verified("wp387_p2_twoview", &done, &["m.cpp"]);
    for want in [
        "#define BEGIN_REGISTER_VP_INTRINSIC(VPID, MASKPOS, EVLPOS) case ::legacy::Intrinsic::VPID: return MASKPOS;",
        "#define BEGIN_REGISTER_VP_INTRINSIC(VPID, MASKPOS, EVLPOS) case ::legacy::Intrinsic::VPID:",
        "#define BEGIN_REGISTER_VP_INTRINSIC(VPID, MASKPOS, EVLPOS) case ::legacy::Intrinsic::VPID: return #VPID;",
    ] {
        assert_t2_line(&done, "m.cpp", want);
    }
    assert_eq!(engine_text(&done, "vp.def"), VP_DEF);
    assert_eq!(t1_count(&done, "m4.rq.head.written"), 3);
}

/// Proof p6a's source (`-DTOGETHER`) on `legacy`, and a mover beside it.
const P6A: &str = "\
namespace legacy { namespace X86 { inline int get_A() { return 1; } inline int get_B() { return 2; } } }
namespace legacy { inline int other() { return 0; } }
#define GET(N) legacy::X86::get_##N()
int main() { return GET(A) + GET(B) + legacy::other() == 3 ? 0 : 1; }
";

/// p6a `-DTOGETHER_MOVED -DBODY_MASON` on the engine: the family moves
/// together; the head is respelled `::acme::X86` once for both landings.
#[test]
fn wp387_p6a_moved_together_respelled() {
    let done = converge("wp387_p6a_moved", &[("m.cpp", P6A)], &one("m.cpp"), "");
    assert_t1_verified("wp387_p6a_moved", &done, &["m.cpp"]);
    assert_t2_line(&done, "m.cpp", "#define GET(N) ::acme::X86::get_##N()");
    assert_eq!(t1_count(&done, "m4.rq.head.landings"), 2);
}

/// p6a `-DSPLIT` and its two writes (`BODY_MASON`, `BODY_UNROOTED`) on the
/// engine: `get_A` pinned, `get_B` would move. The two landings need two
/// heads: `refuse(macro_body)`, cause `family_split`, pinned by the mover
/// among the landings' anchors (`get_B`), never by `get_A`.
#[test]
fn wp387_p6a_split_refuses_family_split() {
    let policy = "stay legacy::X86::get_A\n";
    let done = converge("wp387_p6a_split", &[("m.cpp", P6A)], &one("m.cpp"), policy);
    assert_refused_cause(
        "wp387_p6a_split",
        &done,
        "macro_body",
        "m4.rq.head.family_split",
        "legacy::X86::get_B()",
    );
}

/// p6a with a relative head inside a mover (`user`): the split refuses
/// `family_split`, pinned by the family's mover `get_B` alone; the
/// landings' holder `user` is no pin (pinning it would not reunite the
/// family).
#[test]
fn wp387_p6a_split_relative_head_pins_the_family_only() {
    let src = "namespace legacy {\nnamespace X86 { inline int get_A() { return 1; } inline int get_B() { return 2; } }\n#define GET(N) X86::get_##N()\ninline int user() { return GET(A) + GET(B); }\n}\nint main() { return legacy::user() == 3 ? 0 : 1; }\n";
    let done =
        converge("wp387_p6a_rel", &[("m.cpp", src)], &one("m.cpp"), "stay legacy::X86::get_A\n");
    assert_refused_cause(
        "wp387_p6a_rel",
        &done,
        "macro_body",
        "m4.rq.head.family_split",
        "legacy::X86::get_B()",
    );
}

/// p6a `-DTOGETHER` on the engine: the family pinned together (what the
/// `family_split` pin gives the next round). Both landings keep; the head is
/// as written, and the mover beside it moves.
#[test]
fn wp387_p6a_pinned_together_keeps() {
    let policy = "stay legacy::X86::get_A\nstay legacy::X86::get_B\n";
    let done = converge("wp387_p6a_together", &[("m.cpp", P6A)], &one("m.cpp"), policy);
    assert_t1_verified("wp387_p6a_together", &done, &["m.cpp"]);
    assert_t2_line(&done, "m.cpp", "#define GET(N) legacy::X86::get_##N()");
}

/// Proof p6b (`-DROOT_ARG`) on `legacy`: the root an argument also pasted
/// into a declared name.
const P6B: &str = "\
namespace legacy { struct Foo { int v = 5; }; }
#define REG(NS, T) NS::T NS##_##T##_reg;
REG(legacy, Foo)
int main() { return legacy_Foo_reg.v == 5 ? 0 : 1; }
";

/// p6b on the engine (R1): the head `legacy` is an argument a paste also
/// reads. Respelling it renames `legacy_Foo_reg` (`-DARG_EDITED`):
/// `refuse(pasted)`, cause `pasted` (`m4.rq.head.pasted`), pinned by
/// `legacy::Foo`.
#[test]
fn wp387_p6b_pasted_root_refuses() {
    let done = converge("wp387_p6b", &[("m.cpp", P6B)], &one("m.cpp"), "");
    assert_refused_cause("wp387_p6b", &done, "pasted", "m4.rq.head.pasted", "legacy::Foo");
}

/// R1, a head component made by `##`: the root `legacy` is a paste's
/// result, so no byte of it is written to respell. `refuse(pasted)`, cause
/// `pasted`, pinned by the found entity alone (rooted by its spelling).
#[test]
fn wp387_r1_pasted_head_component_refuses() {
    let src = "namespace legacy { namespace X86 { inline int get_A() { return 1; } } }\n#define CAT(a, b) a##b\n#define GET CAT(leg, acy)::X86::get_A()\nint main() { return GET - 1; }\n";
    let done = converge("wp387_r1_made", &[("m.cpp", src)], &one("m.cpp"), "");
    assert_refused_cause(
        "wp387_r1_made",
        &done,
        "pasted",
        "m4.rq.head.pasted",
        "legacy::X86::get_A()",
    );
}

/// H5 at a head site: the rooted head `::legacy::X86` would write `legacy`
/// into a definition whose parameter is `legacy` (it would be substituted):
/// `refuse(macro_body)`, cause `captured`.
#[test]
fn wp387_h5_parameter_captures_head() {
    let src = "namespace legacy { namespace X86 { inline int get_A() { return 1; } } inline int user(); }\nnamespace legacy {\n#define GET(legacy, N) (X86::get_##N() + legacy)\ninline int user() { return GET(0, A); }\n}\nint main() { return legacy::user() - 1; }\n";
    let done =
        converge("wp387_h5_param", &[("m.cpp", src)], &one("m.cpp"), "stay legacy::X86::get_A\n");
    assert_refused_cause(
        "wp387_h5_param",
        &done,
        "macro_body",
        "m4.rq.head.captured",
        "legacy::user()",
    );
}

/// H5 at a tier-2 site (a finding on WP-373): the rooted spelling
/// `::legacy::inner::f()` would write `legacy`, a macro defined where the
/// body is expanded: `refuse(macro_body)`, cause `captured`.
#[test]
fn wp387_h5_macro_name_captures_body() {
    let src = "namespace legacy { namespace inner { inline int f() { return 1; } } }\nnamespace legacy {\n#define V inner::f()\n#define legacy oops\ninline int g() { return V; }\n#undef legacy\n}\nint main() { return legacy::g() - 1; }\n";
    let done =
        converge("wp387_h5_macro", &[("m.cpp", src)], &one("m.cpp"), "stay legacy::inner::f\n");
    assert_refused_cause("wp387_h5_macro", &done, "macro_body", "m4.rq.t2.captured", "legacy::g()");
}

/// D3, a forwarded argument: `OUTER(Y)` passes `Y` on to `INNER`, whose
/// list writes the head. Kiln's `origin` of the anchor's token leads
/// through the argument hop to `INNER`'s parameter; the head is respelled
/// in `INNER`'s list, `OUTER`'s unchanged.
#[test]
fn wp387_forwarded_argument_anchor_is_a_head_site() {
    let src = "namespace legacy { struct Y { int v = 4; }; }\n#define INNER(T) legacy::T{}\n#define OUTER(T) INNER(T)\nint main() { return OUTER(Y).v - 4; }\n";
    let done = converge("wp387_forward", &[("m.cpp", src)], &one("m.cpp"), "");
    assert_t1_verified("wp387_forward", &done, &["m.cpp"]);
    assert_t2_line(&done, "m.cpp", "#define INNER(T) ::acme::T{}");
    assert_t2_line(&done, "m.cpp", "#define OUTER(T) INNER(T)");
}

/// An argument hop inside the head's definition: `GET(N)`'s list passes
/// `N` to `ID`, so Kiln's `origin` of the anchor's token is `ID`'s
/// argument, whose `from` leads to `GET`'s parameter token after the head.
/// The head is respelled in `GET`'s list.
#[test]
fn wp387_hop_to_the_heads_definition() {
    let src = "namespace legacy { namespace X86 { inline int get_A() { return 1; } } }\n#define ID(x) x\n#define GET(N) legacy::X86::ID(N)()\nint main() { return GET(get_A) - 1; }\n";
    let done = converge("wp387_hop", &[("m.cpp", src)], &one("m.cpp"), "");
    assert_t1_verified("wp387_hop", &done, &["m.cpp"]);
    assert_t2_line(&done, "m.cpp", "#define GET(N) ::acme::X86::ID(N)()");
}

/// A head site whose anchor has no identifier (`operator+`, an argument)
/// has no member for its head obligation (§3.4): `refuse(macro_body)`,
/// cause `record_gap`, never written without one.
#[test]
fn wp387_anchor_without_identifier_is_record_gap() {
    let src = "namespace legacy { struct S { int v; }; inline int operator+(S a, S b) { return a.v + b.v; } }\n#define CALL(F) legacy::F\nint main() { legacy::S a{1}, b{2}; return CALL(operator+)(a, b) - 3; }\n";
    let done = converge("wp387_gap", &[("m.cpp", src)], &one("m.cpp"), "");
    assert_refused_cause(
        "wp387_gap",
        &done,
        "macro_body",
        "m4.rq.head.record_gap",
        "legacy::operator+(legacy::S, legacy::S)",
    );
}

/// H1 (a), C1 (`Attribute::ENUM_NAME`): the leader through the anchor
/// written in one replacement list, the tail an argument. The tail no
/// longer makes the name X: the site is the qualifier through the anchor,
/// respelled rooted.
#[test]
fn wp387_h1a_tail_from_argument_is_a_body_site() {
    let src = "namespace legacy { struct Attribute { enum Kind { A = 1, B = 2 }; }; }\n#define ATTR(ENUM_NAME) legacy::Attribute::ENUM_NAME\nint main() { return ATTR(A) + ATTR(B) - 3; }\n";
    let done = converge("wp387_h1a", &[("m.cpp", src)], &one("m.cpp"), "");
    assert_t1_verified("wp387_h1a", &done, &["m.cpp"]);
    assert_t2_line(&done, "m.cpp", "#define ATTR(ENUM_NAME) ::acme::Attribute::ENUM_NAME");
}

// Review round 1. Each case is refused with a real pin (never `pin none`)
// and leaves every file as written.

/// F1 (H3, `spec/landed/migrate/WP-387.md` §3): a relative head expanded in
/// two scopes whose `X86` are different namespaces. Both anchors stay
/// (policy), `a::user` moves and `b::user` stays: rooted, the landings need
/// `::legacy::a::X86` and `::legacy::b::X86`, a split no anchor's move
/// makes. The refusal is pinned by the moving holder `legacy::a::user()`:
/// staying it makes both landings keep the head as written.
#[test]
fn wp387_family_split_without_a_moving_anchor_pins_the_holder() {
    let src = "namespace legacy {\nnamespace a { namespace X86 { inline int get_A() { return 1; } } }\nnamespace b { namespace X86 { inline int get_A() { return 2; } } }\n#define GET(N) X86::get_##N()\nnamespace a { inline int user() { return GET(A); } }\nnamespace b { inline int user() { return GET(A); } }\n}\nint main() { return legacy::a::user() + legacy::b::user() - 3; }\n";
    let policy = "stay legacy::a::X86::get_A\nstay legacy::b::X86::get_A\nstay legacy::b::user\n";
    let done = converge("wp387_split_holder", &[("m.cpp", src)], &one("m.cpp"), policy);
    assert_eq!(engine(&done).pin_none, 0);
    assert_refused_cause(
        "wp387_split_holder",
        &done,
        "macro_body",
        "m4.rq.head.family_split",
        "legacy::a::user()",
    );
}

/// One head's bytes `legacy` land twice: `Q(Foo)` (a head site, `Foo`
/// moves) and `Q(sub::Bar)` (its head `legacy::sub` is body and argument,
/// no head site). `sub::Bar` stays. Writing `::acme` for `Foo` would make
/// `Q(sub::Bar)` read `::acme::sub::Bar`: the site's fates refuse it
/// (`use_unrecorded`), pinned by `legacy::Foo`.
#[test]
fn wp387_head_beside_mixed_head_landing_refuses() {
    let src = "namespace legacy { struct Foo { int v = 1; }; namespace sub { struct Bar { int v = 2; }; } }\n#define Q(x) legacy::x\nint main() { Q(Foo) f; Q(sub::Bar) b; return f.v + b.v - 3; }\n";
    let done = converge("wp387_mixed", &[("m.cpp", src)], &one("m.cpp"), "stay legacy::sub::Bar\n");
    assert_refused_cause(
        "wp387_mixed",
        &done,
        "macro_body",
        "m4.rq.head.use_unrecorded",
        "legacy::Foo",
    );
}

/// The same head's bytes land as a head site (`Q(get_B)`, moves) and with
/// an anchor written as file text after an empty argument (`Q() get_A`,
/// stays): `refuse(macro_body)`, cause `use_unrecorded`, pinned by
/// `get_B`.
#[test]
fn wp387_head_beside_file_text_anchor_refuses() {
    let src = "namespace legacy { namespace X86 { inline int get_A() { return 1; } inline int get_B() { return 2; } } }\n#define Q(x) legacy::X86::x\nint main() { return Q(get_B)() + Q() get_A() - 3; }\n";
    let done =
        converge("wp387_filetext", &[("m.cpp", src)], &one("m.cpp"), "stay legacy::X86::get_A\n");
    assert_refused_cause(
        "wp387_filetext",
        &done,
        "macro_body",
        "m4.rq.head.use_unrecorded",
        "legacy::X86::get_B()",
    );
}

/// p6a across two observers: `a.cpp` reads `GET(A)` (`get_A` stays),
/// `b.cpp` reads `GET(B)` (`get_B` moves). Each observer's site agrees with
/// itself (`b.cpp` writes the head, `a.cpp` keeps it); the reduce finds the
/// two claims `contested`, pinned by `get_B`. Nothing is written.
#[test]
fn wp387_family_split_across_observers_is_contested() {
    const H: &str = "#pragma once\nnamespace legacy { namespace X86 { inline int get_A() { return 1; } inline int get_B() { return 2; } } }\n#define GET(N) legacy::X86::get_##N()\n";
    let a = "#include \"h.h\"\nint a() { return GET(A); }\n";
    let b = "#include \"h.h\"\nint a();\nint main() { return a() + GET(B) - 3; }\n";
    let done = converge(
        "wp387_xobs",
        &[("h.h", H), ("a.cpp", a), ("b.cpp", b)],
        &[("a.cpp", &[][..]), ("b.cpp", &[][..])],
        "stay legacy::X86::get_A\n",
    );
    assert_refused_cause(
        "wp387_xobs",
        &done,
        "contested",
        "m4.rq.head.written",
        "legacy::X86::get_B()",
    );
    assert_eq!(t1_count(&done, "m4.rq.head.sites"), 2);
}

/// A stringized copy of a head-site expansion: `S(Q(Foo))` is
/// `"legacy::Foo"`; respelling the head would change the string (and the
/// exit). `refuse(macro_body)`, cause `stringized_only`, pinned by
/// `legacy::Foo`.
#[test]
fn wp387_head_stringized_copy_refuses() {
    let src = "namespace legacy { struct Foo { int v = 1; }; }\n#define Q(x) legacy::x\n#define S2(x) #x\n#define S(x) S2(x)\nint main() { Q(Foo) f; const char *s = S(Q(Foo)); return f.v + (s[0] == 'l' ? 0 : 7) - 1; }\n";
    let done = converge("wp387_str", &[("m.cpp", src)], &one("m.cpp"), "");
    assert_refused_cause(
        "wp387_str",
        &done,
        "macro_body",
        "m4.rq.head.stringized_only",
        "legacy::Foo",
    );
}

/// H5 with the `--to` name as a parameter: the rooted head `::acme::X86`
/// would write `acme`, which `GET` substitutes. `refuse(macro_body)`, cause
/// `captured`.
#[test]
fn wp387_h5_parameter_named_like_the_target() {
    let src = "namespace legacy { namespace X86 { inline int get_A() { return 1; } } }\n#define GET(acme, N) (legacy::X86::get_##N() + acme)\nint main() { return GET(0, A) - 1; }\n";
    let done = converge("wp387_h5acme", &[("m.cpp", src)], &one("m.cpp"), "");
    assert_refused_cause(
        "wp387_h5acme",
        &done,
        "macro_body",
        "m4.rq.head.captured",
        "legacy::X86::get_A()",
    );
}

/// The token-join check at a head site: `:` right before the head
/// (`?0:legacy::X86::...`). Rooted it would lex `:::`: `spell_rejected`,
/// pinned by `get_A`.
#[test]
fn wp387_head_after_colon_is_spell_rejected() {
    let src = "namespace legacy { namespace X86 { inline int get_A() { return 1; } } }\n#define GET(c, N) ((c)?0:legacy::X86::get_##N())\nint main() { return GET(false, A) - 1; }\n";
    let done = converge("wp387_colon", &[("m.cpp", src)], &one("m.cpp"), "");
    assert_refused_cause(
        "wp387_colon",
        &done,
        "spell_rejected",
        "m4.rq.head.sites",
        "legacy::X86::get_A()",
    );
    assert_spell_codes("wp387_colon", &engine(&done), "splice_joins_tokens");
}
