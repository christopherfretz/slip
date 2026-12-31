//! WP-385 (macro-viability design §3.4, `HeadObligation`): head obligations
//! in one observer. An edit wrote the namespace qualifier of a name whose
//! anchor is not written beside it: made by `##` (C3,
//! `llvm::X86::FEATURE_##ENUM`) or delivered from an argument (C2,
//! `case Intrinsic::VPID:`). The obligation is `(file, hi, members)`: `hi`
//! is the end of the anchor's carrier in the replacement list, each member
//! an anchor's spelling and the key it must denote.
//!
//! Every expansion of the definition gives its anchor at the one `hi`, so
//! each answering name is judged by its own referent, and a member holds
//! only when every expansion answered (Kiln's `PpRecord::expansions_of`
//! against the expansion each answer is tied to by Kiln's `origin`).
//!
//! The snippets are post-images with no rule: the pre-image key of each
//! member is the key of the same declaration in the same parse.

use slip_digest::query::Keys;
use slip_digest::spelling::{HeadObligation, Spelling, WalkInputs, check_spellings_and_heads};
use slip_digest::{Input, ReadOnly};
use slip_kiln::kiln::source::FileId;
use slip_model::keys::RuleTable;

/// One head obligation: in file `file`, `hi` the end of the first `marker`,
/// members `(ident, display name of the entity meant)`.
type Head<'a> = (&'a str, &'a str, &'a [(&'a str, &'a str)]);

/// The answers of the heads `heads` in one parse of `files` (`main.cpp`
/// first), each member's key that of the declaration displayed as given.
fn run(files: &[(&str, &str)], heads: &[Head<'_>]) -> Vec<Vec<Spelling>> {
    run_on(true, files, heads)
}

/// [`run`], with Kiln's written-name tables recorded only when `tables`. A
/// head whose file is `""` takes its `hi` in the first file.
fn run_on(tables: bool, files: &[(&str, &str)], heads: &[Head<'_>]) -> Vec<Vec<Spelling>> {
    run_with(tables, &[], files, heads)
}

/// [`run_on`], with the command-line macros `defines` (`-D`).
fn run_with(
    tables: bool,
    defines: &[&str],
    files: &[(&str, &str)],
    heads: &[Head<'_>],
) -> Vec<Vec<Spelling>> {
    let snippet =
        slip_kiln::snippet::Snippet { files, main: files[0].0, include: &[""], std: "c++20" };
    let extra = slip_kiln::snippet::Extra { defines, ..Default::default() };
    let check = |p: &slip_kiln::snippet::Parsed<'_>| {
        assert_eq!(p.errors, 0, "{}", p.diagnostics);
        let paths: Vec<Vec<u8>> =
            p.sm.file_ids()
                .map(|f| p.path(f).map(|s: &str| s.as_bytes().to_vec()).unwrap_or_default())
                .collect();
        let path = |f: FileId| paths.get(f.index()).cloned().unwrap_or_default();
        let input =
            Input { ast: p.ast, sm: p.sm, subject_path: &path, inclusions: Some(p.inclusions()) };
        let mut keys = Keys::new(&input);
        let mut key_of = |name: &str| {
            let d = p
                .ast
                .decls
                .ids()
                .find(|&d| slip_digest::display_name(p.ast, d) == name)
                .unwrap_or_else(|| panic!("no declaration `{name}`"));
            keys.key_id(d).expect("a key")
        };
        let obligations: Vec<HeadObligation> = heads
            .iter()
            .map(|&(file, marker, members)| {
                let text = files.iter().find(|f| f.0 == file).map_or(files[0].1, |f| f.1);
                let hi = (text.find(marker).expect("marker") + marker.len()) as u32;
                let mut members: Vec<(Vec<u8>, slip_model::Digest)> =
                    members.iter().map(|&(i, n)| (i.as_bytes().to_vec(), key_of(n))).collect();
                members.sort();
                HeadObligation { file: file.as_bytes().to_vec(), hi, members }
            })
            .collect();
        let none = RuleTable::empty();
        let walk = WalkInputs {
            rules: &none,
            read_only: ReadOnly::EVERY_FILE,
            existing: &[],
            existing_local: &[],
            existing_openings: &[],
        };
        check_spellings_and_heads(p.unit(), &input, &walk, &[], &obligations).1
    };
    if tables {
        slip_kiln::snippet::parse_with_tables(&snippet, &extra, check)
    } else {
        slip_kiln::snippet::parse_with(&snippet, &extra, check)
    }
    .unwrap()
}

/// [`run`] of one head on `main.cpp` alone.
fn one(src: &str, marker: &str, members: &[(&str, &str)]) -> Vec<Spelling> {
    run(&[("main.cpp", src)], &[("main.cpp", marker, members)]).remove(0)
}

fn fails(s: &Spelling) -> bool {
    matches!(s, Spelling::Fails { .. })
}

// ---------------------------------------------------------------------------
// Proof p1 (C3): the qualifier written in the body, the anchor pasted.
// ---------------------------------------------------------------------------

/// The shape of `X86TargetParser.def`: a forwarding default
/// (`X86_FEATURE_COMPAT -> X86_FEATURE`) and an empty `X86_FEATURE`.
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

/// Proof p1 after the move with the qualifiers respelled (`-DMOVED
/// -DQSITE`): `:740` (`X86_FEATURE_COMPAT` alone, `::mason::X86::` rooted)
/// and `:49` (`X86_FEATURE` alone, reached through the forwarding default).
const P1: &str = "\
namespace mason { namespace X86 {
enum ProcessorFeatures {
#define X86_FEATURE(ENUM, STR) FEATURE_##ENUM,
#include \"x86.def\"
  CPU_FEATURE_MAX
};
} }
#define X86_FEATURE(ENUM, STR) constexpr int Feature##ENUM = {::mason::X86::FEATURE_##ENUM};
#include \"x86.def\"
namespace mason { namespace X86 { int parse(const char *s); } }
int mason::X86::parse(const char *s) {
  int r = 0;
#define X86_FEATURE_COMPAT(ENUM, STR, PRIORITY) if (s[0] == STR[0]) r += 1 + ::mason::X86::FEATURE_##ENUM;
#include \"x86.def\"
  return r;
}
";

const CMOV: (&str, &str) = ("FEATURE_CMOV", "mason::X86::FEATURE_CMOV");
const AVX: (&str, &str) = ("FEATURE_AVX", "mason::X86::FEATURE_AVX");
const NF: (&str, &str) = ("FEATURE_NF", "mason::X86::FEATURE_NF");

/// The `:49` site's carrier (`X86_FEATURE`'s second definition) and the
/// `:740` site's (`X86_FEATURE_COMPAT`'s).
const AT_49: &str = "= {::mason::X86::FEATURE_##ENUM";
const AT_740: &str = "r += 1 + ::mason::X86::FEATURE_##ENUM";

fn p1(heads: &[Head<'_>]) -> Vec<Vec<Spelling>> {
    run(&[("main.cpp", P1), ("x86.def", X86_DEF)], heads)
}

/// p1: each site's members are the anchors its expansions make, and every
/// one holds. `:49` expands `X86_FEATURE` three times (two through the
/// forwarding default), `:740` `X86_FEATURE_COMPAT` twice.
#[test]
fn wp385_p1_head_sites_hold() {
    let got = p1(&[("main.cpp", AT_49, &[CMOV, AVX, NF]), ("main.cpp", AT_740, &[CMOV, AVX])]);
    assert_eq!(got[0], vec![Spelling::Holds; 3], ":49");
    assert_eq!(got[1], vec![Spelling::Holds; 2], ":740");
}

/// A head edit with a wrong replacement fails for exactly the identifiers
/// it breaks: `FEATURE_AVX` meant as `FEATURE_NF` fails, the others hold
/// (members ascend by spelling: `FEATURE_AVX`, `FEATURE_CMOV`).
#[test]
fn wp385_p1_wrong_key_fails_exactly_its_identifier() {
    let wrong_avx = ("FEATURE_AVX", "mason::X86::FEATURE_NF");
    let got = p1(&[("main.cpp", AT_740, &[CMOV, wrong_avx])]);
    assert!(fails(&got[0][0]), "{:?}", got[0]);
    assert_eq!(got[0][1], Spelling::Holds);
    let Spelling::Fails { found_name, .. } = &got[0][0] else { unreachable!() };
    assert!(found_name.contains("FEATURE_AVX"), "{found_name}");
}

/// An answer whose spelling is no member's fails the whole obligation:
/// `:740` also makes `FEATURE_AVX`, which the obligation does not list.
#[test]
fn wp385_p1_identifier_with_no_member_fails() {
    let got = p1(&[("main.cpp", AT_740, &[CMOV])]);
    assert_eq!(got[0].len(), 1);
    let Spelling::Fails { found_name, .. } = &got[0][0] else { panic!("{:?}", got[0]) };
    assert!(found_name.contains("FEATURE_AVX"), "{found_name}");
}

/// A definition never expanded gives no answer: not seen, which is neutral
/// over the run. A `hi` that is the end of no carrier (one byte short) in
/// a definition that is expanded is answered by no expansion: incomplete
/// (review round 1, F2), never neutral.
#[test]
fn wp385_unexpanded_is_not_seen() {
    let src = "namespace mason { namespace X86 { enum F { FEATURE_AVX }; } }\n\
               #define F(E) ::mason::X86::FEATURE_##E\n";
    assert_eq!(one(src, "FEATURE_##E", &[AVX]), vec![Spelling::NotSeen]);
    let used = format!("{src}int a = F(AVX);\n");
    assert_eq!(one(&used, "FEATURE_##E", &[AVX]), vec![Spelling::Holds]);
    assert_eq!(one(&used, "FEATURE_##", &[AVX]), vec![Spelling::Incomplete]);
}

/// An expansion that gives no name verify sees (its result only
/// stringised, by `STR2(F(AVX))`) leaves the obligation incomplete: the
/// expansion that does answer proves nothing alone, so the member is
/// incomplete, never held. Without the stringised use it holds.
///
/// Review round 1, F2: the hidden expansion's anchor may be any member's,
/// so a member no name answers is incomplete too, not neutral; complete,
/// it is not seen.
#[test]
fn wp385_an_expansion_seen_by_no_name_is_incomplete() {
    let src = "namespace mason { namespace X86 { enum F { FEATURE_AVX, FEATURE_CMOV }; } }\n\
               #define F(E) ::mason::X86::FEATURE_##E\n\
               #define STR(x) #x\n#define STR2(x) STR(x)\n\
               int a = F(AVX);\n";
    assert_eq!(one(src, "FEATURE_##E", &[AVX]), vec![Spelling::Holds]);
    assert_eq!(one(src, "FEATURE_##E", &[AVX, CMOV]), vec![Spelling::Holds, Spelling::NotSeen]);
    let hidden = format!("{src}const char *s = STR2(F(AVX));\n");
    assert_eq!(one(&hidden, "FEATURE_##E", &[AVX]), vec![Spelling::Incomplete]);
    assert_eq!(one(&hidden, "FEATURE_##E", &[AVX, CMOV]), vec![Spelling::Incomplete; 2]);
    // A failing member still fails: `FEATURE_AVX` meant as `FEATURE_CMOV`.
    let wrong = ("FEATURE_AVX", "mason::X86::FEATURE_CMOV");
    let got = one(&hidden, "FEATURE_##E", &[wrong, CMOV]);
    assert!(fails(&got[0]), "{got:?}");
    assert_eq!(got[1], Spelling::Incomplete);
}

const NONE: (&str, &str) = ("FEATURE_", "mason::X86::FEATURE_");

/// WP-897 (`spec/landed/verify/WP-385.md` §4 rule 2): the anchor of an
/// expansion whose right operand is empty is the body's own token, and it
/// answers at the end of the paste, tied to its expansion. It is compared as
/// every other answer: with another key it fails its member, and as no
/// member's spelling it fails every one.
#[test]
fn wp897_the_left_operand_alone_answers_for_the_paste() {
    let src = "namespace mason { namespace X86 { enum F { FEATURE_, FEATURE_AVX, FEATURE_CMOV }; } }\n\
               #define F(E) ::mason::X86::FEATURE_##E\n\
               int a = F(AVX), b = F();\n";
    assert_eq!(one(src, "FEATURE_##E", &[NONE, AVX]), vec![Spelling::Holds; 2]);
    assert_eq!(
        one(src, "FEATURE_##E", &[NONE, AVX, CMOV]),
        vec![Spelling::Holds, Spelling::Holds, Spelling::NotSeen]
    );
    let got = one(src, "FEATURE_##E", &[AVX]);
    assert!(fails(&got[0]), "{got:?}");
    let got = one(src, "FEATURE_##E", &[("FEATURE_", "mason::X86::FEATURE_CMOV"), AVX]);
    assert!(fails(&got[0]), "{got:?}");
    assert_eq!(got[1], Spelling::Holds);
    // Two expansions whose own token names two entities: the one that is not
    // the member's fails it, in either order.
    let two = |first: &str, second: &str| {
        format!(
            "namespace mason {{ namespace X86 {{ enum F {{ FEATURE_ }}; }} }}\n\
             namespace other {{ namespace X86 {{ enum F {{ FEATURE_ }}; }} }}\n\
             #define F(E) X86::FEATURE_##E\n\
             namespace {first} {{ int a = F(); }}\nnamespace {second} {{ int b = F(); }}\n"
        )
    };
    for (first, second) in [("mason", "other"), ("other", "mason")] {
        let got = one(&two(first, second), "FEATURE_##E", &[NONE]);
        assert!(fails(&got[0]), "{first}: {got:?}");
    }
}

/// WP-897 (`spec/landed/verify/WP-385.md` §4 rule 2): what is no such anchor
/// answers nothing, and the obligation stays incomplete: a token with no
/// qualifier, one whose qualifier is not in the same expansion's body, and one
/// in a longer chain. A right operand ends where its paste does, so it always
/// answered.
#[test]
fn wp897_another_token_left_of_a_paste_answers_nothing() {
    let names = "namespace mason { namespace X86 { enum F { FEATURE_, _B, FEATURE_AVX }; } }\n\
                 using namespace mason::X86;\n";
    for (tag, body, call, marker, member) in [
        ("bare", "F(E) FEATURE_##E", "F()", "FEATURE_##E", NONE),
        ("argument", "F(Q, E) Q::FEATURE_##E", "F(mason::X86,)", "FEATURE_##E", NONE),
        ("right", "F(E) ::mason::X86::E##_B", "F()", "E##_B", ("_B", "mason::X86::_B")),
        ("chain", "F(E, G) ::mason::X86::FEATURE_##E##G", "F(,)", "FEATURE_##E##G", NONE),
    ] {
        let src = format!("{names}#define {body}\nint a = {call};\n");
        // The right operand's own carrier ends where the paste does.
        let want = if tag == "right" { Spelling::Holds } else { Spelling::Incomplete };
        assert_eq!(one(&src, marker, &[member]), vec![want], "{tag}");
    }
}

/// The name's first token must be a body token of the **same** expansion
/// (`spec/landed/verify/WP-385.md` §4 rule 2). Here it comes from `H`, another
/// definition, whose token index lies before the paste of `F` by chance only:
/// the name answers nothing for the paste, and the expansion has no answer.
#[test]
fn wp897_a_first_token_of_another_expansion_answers_nothing() {
    let src = "namespace mason { namespace X86 { enum F { FEATURE_ }; } }\n\
               #define H mason::X86::\n\
               #define F(E) H FEATURE_##E\n\
               int a = F();\n";
    assert_eq!(one(src, "FEATURE_##E", &[NONE]), vec![Spelling::Incomplete]);
}

// ---------------------------------------------------------------------------
// Proof p2 (C2): the qualifier written in the body, the anchor an argument.
// ---------------------------------------------------------------------------

const VP_DEF: &str = "\
#ifndef BEGIN_REGISTER_VP_INTRINSIC
#define BEGIN_REGISTER_VP_INTRINSIC(VPID, MASKPOS, EVLPOS)
#endif
BEGIN_REGISTER_VP_INTRINSIC(vp_add, 2, 3)
BEGIN_REGISTER_VP_INTRINSIC(vp_sub, 2, 3)
#undef BEGIN_REGISTER_VP_INTRINSIC
";

/// Proof p2 with the users moved and each includer's qualifier respelled
/// (`-DTWOVIEW -DQSITE`): the enum stays in `llvm`, three definitions read
/// the one list, and one of them stringises the argument too.
const P2: &str = "\
namespace llvm { namespace Intrinsic {
enum ID : unsigned {
  not_intrinsic = 0,
#define BEGIN_REGISTER_VP_INTRINSIC(VPID, MASKPOS, EVLPOS) VPID,
#include \"vp.def\"
};
} }
namespace mason {
namespace Intrinsic { inline int vp_add_marker() { return 7; } }
int maskPos(llvm::Intrinsic::ID id);
const char *name(llvm::Intrinsic::ID id);
}
using namespace mason;
int mason::maskPos(llvm::Intrinsic::ID id) {
  switch (id) {
#define BEGIN_REGISTER_VP_INTRINSIC(VPID, MASKPOS, EVLPOS) case ::llvm::Intrinsic::VPID: return MASKPOS;
#include \"vp.def\"
  default: return -1;
  }
}
const char *mason::name(llvm::Intrinsic::ID id) {
  switch (id) {
#define BEGIN_REGISTER_VP_INTRINSIC(VPID, MASKPOS, EVLPOS) case ::llvm::Intrinsic::VPID: return #VPID;
#include \"vp.def\"
  default: return \"\";
  }
}
";

const ADD: (&str, &str) = ("vp_add", "llvm::Intrinsic::vp_add");
const SUB: (&str, &str) = ("vp_sub", "llvm::Intrinsic::vp_sub");

/// p2: each definition is its own obligation (design D1), and both hold;
/// the `.def`'s arguments are not edited.
#[test]
fn wp385_p2_each_definition_holds() {
    let mask = "return MASKPOS;";
    let name = "return #VPID;";
    let at = |m: &str| {
        let i = P2.find(m).unwrap();
        P2[..i].rfind("::VPID").unwrap() + "::VPID".len()
    };
    let (a, b) = (at(mask), at(name));
    let ma = &P2[..a];
    let mb = &P2[..b];
    let got = run(
        &[("main.cpp", P2), ("vp.def", VP_DEF)],
        &[("main.cpp", ma, &[ADD, SUB]), ("main.cpp", mb, &[ADD, SUB])],
    );
    assert_eq!(got[0], vec![Spelling::Holds; 2]);
    assert_eq!(got[1], vec![Spelling::Holds; 2]);
    // A wrong member: `vp_sub` meant as `vp_add`.
    let wrong = ("vp_sub", "llvm::Intrinsic::vp_add");
    let got = run(&[("main.cpp", P2), ("vp.def", VP_DEF)], &[("main.cpp", ma, &[ADD, wrong])]);
    assert_eq!(got[0][0], Spelling::Holds);
    assert!(fails(&got[0][1]), "{:?}", got[0]);
}

// ---------------------------------------------------------------------------
// The review's attack: two expansions of one head, one resolving to
// another entity. Every lookup this check makes has its own pair: each
// expansion alone, then both in each order.
// ---------------------------------------------------------------------------

/// `acme::f_x(char)` declared before `b`: `a` passes an `int` and finds
/// `f_x(int)` wherever it is, `b` passes a `char` and finds `f_x(char)`.
/// So in `b` then `a`, a failing answer comes before a holding one.
const DECL: &str = "namespace acme { int f_x(int); }\n";
const LATER: &str = "namespace acme { int f_x(char); }\n";
const FX: (&str, &str) = ("f_x", "acme::f_x(int)");

/// The answers of a head `def` (whose carrier ends at the first `marker`)
/// for `a` alone, `b` alone, `a` then `b`, and `b` then `a`.
fn pairs(def: &str, marker: &str, use_a: &str, use_b: &str) -> [Vec<Spelling>; 4] {
    let a = format!("int a(int c) {{ return {use_a}; }}\n");
    let b = format!("int b(char c) {{ return {use_b}; }}\n");
    let a_only = format!("{DECL}{def}{a}{LATER}");
    let b_only = format!("{DECL}{def}{LATER}{b}");
    let ab = format!("{DECL}{def}{a}{LATER}{b}");
    let ba = format!("{DECL}{def}{LATER}{b}{a}");
    [a_only, b_only, ab, ba].map(|src| one(&src, marker, &[FX]))
}

fn assert_attack(tag: &str, got: &[Vec<Spelling>; 4]) {
    assert_eq!(got[0], vec![Spelling::Holds], "{tag}: a alone");
    assert!(fails(&got[1][0]), "{tag}: b alone: {:?}", got[1]);
    assert!(fails(&got[2][0]), "{tag}: a then b: {:?}", got[2]);
    assert!(fails(&got[3][0]), "{tag}: b then a: {:?}", got[3]);
}

/// The anchor made by `##` (the paste chain's body tokens, `Made.body`).
#[test]
fn wp385_attack_pasted_anchor_two_expansions() {
    let def = "#define CALL(N, v) ::acme::f_##N(v)\n";
    assert_attack("pasted", &pairs(def, "f_##N", "CALL(x, c)", "CALL(x, c)"));
}

/// The anchor delivered from an argument (the parameter's body token,
/// `Origin::Arg.use_tok`).
#[test]
fn wp385_attack_argument_anchor_two_expansions() {
    let def = "#define CALL(N, v) ::acme::N(v)\n";
    assert_attack("argument", &pairs(def, "::acme::N", "CALL(f_x, c)", "CALL(f_x, c)"));
}

/// The anchor made by `##` in an outer definition and delivered as an
/// argument of the inner one that holds the head: the carrier is the
/// inner parameter (the first argument hop).
#[test]
fn wp385_attack_pasted_then_forwarded_two_expansions() {
    let def = "#define INNER(x, v) ::acme::x(v)\n#define OUTER(N, v) INNER(f_##N, v)\n";
    assert_attack("forwarded", &pairs(def, "::acme::x", "OUTER(x, c)", "OUTER(x, c)"));
}

/// The head and the paste in an outer definition, the result passed
/// through an inner one: the carrier is the outer paste chain, reached
/// after the argument hop.
#[test]
fn wp385_attack_pasted_in_outer_through_inner_two_expansions() {
    let def = "#define INNER(x, v) x(v)\n#define OUTER(N, v) INNER(::acme::f_##N, v)\n";
    assert_attack("through inner", &pairs(def, "f_##N", "OUTER(x, c)", "OUTER(x, c)"));
}

/// The whole name written in the body (design case (a)): the carrier is
/// the name range, tied to its expansion by Kiln's `origin`.
#[test]
fn wp385_attack_written_anchor_two_expansions() {
    let def = "#define CALL(v) ::acme::f_x(v)\n";
    assert_attack("written", &pairs(def, "::acme::f_x", "CALL(c)", "CALL(c)"));
}

/// A name without a referent at the carrier fails the whole obligation: a
/// dependent call in a template finding both overloads (`b`), beside a
/// resolved one (`a`). `a` alone holds.
#[test]
fn wp385_unresolved_answer_fails() {
    let head = format!(
        "{DECL}{LATER}#define CALL(N, v) ::acme::f_##N(v)\n\
         int a(int c) {{ return CALL(x, c); }}\n"
    );
    assert_eq!(one(&head, "f_##N", &[FX]), vec![Spelling::Holds]);
    let src = format!("{head}template <class T> int b(T t) {{ return CALL(x, t); }}\n");
    let got = one(&src, "f_##N", &[FX]);
    let Spelling::Fails { found: None, .. } = &got[0] else { panic!("{got:?}") };
}

// ---------------------------------------------------------------------------
// Which expansions must answer: every definition whose replacement list
// holds `hi`, a header read twice included.
// ---------------------------------------------------------------------------

/// `h.h` (no guard) defines `F` and is read twice: two definitions of the
/// same bytes. Both definitions' expansions answer: holds. When the second
/// definition's only expansion gives no name, the obligation is
/// incomplete.
#[test]
fn wp385_a_header_read_twice_counts_both_definitions() {
    let h = "#define F(E) ::mason::X86::FEATURE_##E\n";
    let head = "namespace mason { namespace X86 { enum G { FEATURE_AVX }; } }\n\
                #define STR(x) #x\n#define STR2(x) STR(x)\n#include \"h.h\"\n\
                int a = F(AVX);\n#undef F\n#include \"h.h\"\n";
    let both = format!("{head}int b = F(AVX);\n");
    let hidden = format!("{head}const char *s = STR2(F(AVX));\n");
    let got = run(&[("main.cpp", &both), ("h.h", h)], &[("h.h", "FEATURE_##E", &[AVX])]);
    assert_eq!(got[0], vec![Spelling::Holds]);
    let got = run(&[("main.cpp", &hidden), ("h.h", h)], &[("h.h", "FEATURE_##E", &[AVX])]);
    assert_eq!(got[0], vec![Spelling::Incomplete]);
}

/// Two headers of the same layout: `a.h`'s carrier and `b.h`'s end at the
/// same offset. A name carried from `b.h` does not answer `a.h`'s
/// obligation, and `b.h`'s expansions are not `a.h`'s to answer.
#[test]
fn wp385_the_same_offset_in_another_file_does_not_answer() {
    let a_h = "#define CALL(N, v) ::acme::f_##N(v)\n";
    let b_h = "#define CALM(N, v) ::acme::g_##N(v)\n";
    let main = "namespace acme { int f_x(int); int g_x(int); }\n\
                #include \"a.h\"\n#include \"b.h\"\n\
                int a(int c) { return CALL(x, c); }\n\
                int b(int c) { return CALM(x, c); }\n";
    let gx = ("g_x", "acme::g_x(int)");
    let got = run(
        &[("main.cpp", main), ("a.h", a_h), ("b.h", b_h)],
        &[("a.h", "f_##N", &[FX]), ("b.h", "g_##N", &[gx])],
    );
    assert_eq!(got, vec![vec![Spelling::Holds], vec![Spelling::Holds]]);
}

/// A head obligation on text outside any replacement list: the written
/// name answers by its name range, and no expansion is expected.
#[test]
fn wp385_an_obligation_outside_a_replacement_list_is_answered_by_the_name() {
    let src = format!("{DECL}int a(int c) {{ return ::acme::f_x(c); }}\n");
    assert_eq!(one(&src, "::acme::f_x", &[FX]), vec![Spelling::Holds]);
    let wrong = format!("{DECL}{LATER}int a(char c) {{ return ::acme::f_x(c); }}\n");
    assert!(fails(&one(&wrong, "::acme::f_x", &[FX])[0]));
}

/// The qualifier delivered by an argument, the anchor written in the body:
/// the name's first token is a body token (`Origin::Body`), tied to its
/// expansion. Each expansion alone, then both in each order.
#[test]
fn wp385_attack_body_anchor_qualifier_from_an_argument_two_expansions() {
    let def = "#define CALL(Q, v) Q::f_x(v)\n";
    assert_attack("body anchor", &pairs(def, "Q::f_x", "CALL(::acme, c)", "CALL(::acme, c)"));
}

/// Review round 1, F1: a whole name written in an outer definition's
/// replacement list and passed as an argument of an inner one. Its name
/// range's first token reaches the outer body through the inner argument
/// hop (`Origin::Arg`'s `from`), which ties it to the outer expansion.
/// Without that hop the name is untied, the answers are never complete,
/// and the member is never held (mutant X6).
#[test]
fn wp385_written_anchor_forwarded_through_an_inner_argument_holds() {
    let src = "namespace mason { int f_x(int); int f_x(int v) { return v; } }\n\
               #define INNER(x) x\n\
               #define OUTER(v) INNER(::mason::f_x)(v)\n\
               int a = OUTER(1);\nint b = OUTER(2);\n";
    assert_eq!(
        one(src, "INNER(::mason::f_x", &[("f_x", "mason::f_x(int)")]),
        vec![Spelling::Holds]
    );
}

/// Review round 1, F2: a parse whose answers cannot be checked at all
/// leaves every member incomplete, never neutral: one without Kiln's
/// written-name tables, and a head with no file to place a carrier in.
/// With the tables and the file, the same member holds.
#[test]
fn wp385_a_parse_that_cannot_check_leaves_members_incomplete() {
    let src = "namespace mason { namespace X86 { enum F { FEATURE_AVX }; } }\n\
               #define F(E) ::mason::X86::FEATURE_##E\n\
               int a = F(AVX);\n";
    let files = [("main.cpp", src)];
    let at = ("main.cpp", "FEATURE_##E", &[AVX][..]);
    assert_eq!(run(&files, &[at]), vec![vec![Spelling::Holds]]);
    assert_eq!(run_on(false, &files, &[at]), vec![vec![Spelling::Incomplete]]);
    let no_file = ("", "FEATURE_##E", &[AVX][..]);
    assert_eq!(run(&files, &[no_file]), vec![vec![Spelling::Incomplete]]);
}

/// Follow-up (`spec/landed/verify/WP-385.md` §4 rule 4): Kiln gives no
/// bytes (`body_tokens` is `None`) for a command-line definition or a
/// builtin, which every unit has. Kiln records them as written in no
/// source file (`DefSource::CommandLine`, `Builtin`), so they hold no
/// `hi` and the head is checked as before: here one expansion is in the
/// argument of a macro a `-D` one names (`-D WRAP=ID`), and the other has
/// a `-D` macro and a builtin beside it.
#[test]
fn wp385_command_line_definitions_leave_a_head_checked() {
    let src = "namespace mason { namespace X86 { enum F { FEATURE_AVX }; } }\n\
               #define F(E) ::mason::X86::FEATURE_##E\n\
               #define ID(x) x\n\
               int a = WRAP(F(AVX));\nint b = F(AVX) + CFG + __LINE__;\n";
    let files = [("main.cpp", src)];
    let at = ("main.cpp", "FEATURE_##E", &[AVX][..]);
    let got = run_with(true, &["WRAP=ID", "CFG=1"], &files, &[at]);
    assert_eq!(got, vec![vec![Spelling::Holds]]);
}

/// WP-1055: one place read as two entities of one spelling. Each expansion has to
/// find one of them. What finds a third refutes both: which one was meant there is
/// not known.
#[test]
fn wp1055_one_spelling_with_two_members_holds_for_either() {
    let decl = format!("{DECL}{LATER}#define CALL(N, v) ::acme::N(v)\n");
    let uses = "int a(int c) { return CALL(f_x, c); }\nint b(char c) { return CALL(f_x, c); }\n";
    let other = "namespace acme { int f_x(long); }\nint d(long c) { return CALL(f_x, c); }\n";
    let two = [FX, ("f_x", "acme::f_x(char)")];
    let answers = |src: &str, members| one(src, "acme::N", members);
    let src = format!("{decl}{uses}");
    assert_eq!(answers(&src, &two), [Spelling::Holds, Spelling::Holds]);
    assert!(fails(&answers(&src, &[FX])[0]));
    for src in [format!("{decl}{uses}{other}"), format!("{decl}{other}{uses}")] {
        let got = answers(&src, &two);
        assert!(got.iter().all(fails), "{got:?}");
    }
}
