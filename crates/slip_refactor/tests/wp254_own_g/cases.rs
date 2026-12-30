//! WP-254 fix rounds 2 and 3 (designs 254r and 254r2, `docs/design/notes/`): permanent
//! render tests of programs whose generated files (`gen/`) declare, define or name
//! entities under `--from`. A generated file is read-only: Slip edits none of its text.
//! Each case converges, renders, and has clang accept the pre and post
//! images; under `slip_cli`'s `relocate_render_verify` the post is `verified` too.
//!
//! The C++ of every shape is design 254r's `254r-cxx/` (`gen_cases.py`, clang-19).

use super::*;

/// `name` is a unit of a read-only file (`S1`, with any other reason).
fn assert_s1(r: &Done, name: &str) {
    assert!(r.reasons(name).contains(&StayReason::S1Dependency), "{name}:\n{}", r.summary());
}

/// The case converged in one round: no refusal anywhere.
fn assert_no_refusal(r: &Done) {
    assert_eq!(r.rounds.len(), 1, "no refusal expected:\n{}", r.summary());
}

/// The post image of `rel` as the case rendered it.
fn post(r: &Done, rel: &str) -> String {
    std::fs::read_to_string(r.fx.tree.root().join("zz_post").join(rel)).unwrap()
}

// ===================================================================================
// §1 (class A, E): the binding tokens' spelling decides P2.

const API: &str = "#pragma once\nnamespace legacy { int q(); int mv(); }\n";
const USE: &str = "namespace legacy { int mv() { return 2; } }\n\
                   int main() { return $(legacy::q|legacy::q)() + $(legacy::mv|legacy::mv)(); }\n";

/// `a.cpp` of a §1.3 row: `api.h`, then the macro header (unless forced in), the row's
/// own text, then `mv`'s definition and the uses.
fn a_cpp(hdr: Option<&str>, extra: &str, text: &str) -> String {
    let inc = hdr.map(|h| format!("#include \"{h}\"\n")).unwrap_or_default();
    format!("#include \"api.h\"\n{inc}{extra}{text}\n{USE}")
}

/// c07c: a name pasted by a macro of a generated file inside an owned opening: what binds
/// it to `legacy` is the owned opening's name, so it moves with the owned block (design 09
/// §10 row 1), and its qualified definition at file scope is rewritten.
#[test]
fn own_g_generated_paste_made_name_in_owned_opening_moves() {
    let files = [
        ("gen/m.h", "#pragma once\n#define DECLP(n) int n##_x();\n"),
        (
            "a.cpp",
            "#include \"gen/m.h\"\n\
             namespace legacy { DECLP(q) int u() { return q_x(); } }\n\
             int $(legacy::q_x|legacy::q_x)() { return 1; }\n\
             int main() { return $(legacy::u|legacy::u)(); }\n",
        ),
    ];
    let r = run("own_g_c07c", &files, &one("a.cpp"), "");
    assert_no_refusal(&r);
    assert!(!r.stays("legacy::q_x()"), "{}", r.summary());
    assert!(!r.stays("legacy::u()"), "{}", r.summary());
}

/// c08: a stringised name is no declaration and no reference: no reason, no refusal,
/// no edit of the string.
#[test]
fn own_g_stringised_name_is_no_declaration() {
    let m = "#pragma once\n#define STR(x) #x\n";
    let a = a_cpp(
        Some("gen/m.h"),
        "",
        "const char* s = STR(legacy::q);\nstatic_assert(sizeof(STR(legacy::q)) == 10);",
    );
    let files = [("api.h", API), ("gen/m.h", m), ("a.cpp", a.as_str())];
    let r = run("own_g_c08", &files, &one("a.cpp"), "");
    assert_no_refusal(&r);
    // `q` is declared only (S2).
    assert_eq!(r.reasons("legacy::q()"), vec![StayReason::S2DeclaredOnly], "{}", r.summary());
    assert!(!r.stays("legacy::mv()"), "{}", r.summary());
    let a_post = post(&r, "a.cpp");
    assert!(a_post.contains("STR(legacy::q);"), "the string keeps its bytes:\n{a_post}");
}

/// c01, c09: the whole qualified definition in a read-only macro body, expanded in owned
/// code. The name `q` is spelled in the read-only body, so P1 decides first: `S1`, and
/// `mv` moves; the rendered `api.h` splits into `legacy { q }` and `acme { mv }`.
#[test]
fn own_g_readonly_macro_spelled_qualified_definition_is_s1() {
    let m = "#pragma once\n#define DEF_Q int legacy::q() { return 1; }\n";
    let a = a_cpp(Some("dep/m.h"), "", "DEF_Q");
    let files = [("api.h", API), ("dep/m.h", m), ("a.cpp", a.as_str())];
    let r = run("own_g_c09", &files, &one("a.cpp"), "");
    assert_no_refusal(&r);
    assert_eq!(r.reasons("legacy::q()"), vec![StayReason::S1Dependency], "{}", r.summary());
    assert!(!r.stays("legacy::mv()"), "{}", r.summary());
    assert_eq!(post(&r, "dep/m.h"), m, "the read-only file is never edited");
    let api = post(&r, "api.h");
    let flat: String = api.chars().filter(|c| !c.is_whitespace()).collect();
    assert!(
        flat.contains("namespacelegacy{intq();}") && flat.contains("namespaceacme{intmv();}"),
        "api.h must split into legacy {{ q }} and acme {{ mv }}:\n{api}"
    );
}

/// c07a, c10c: the qualifier is a token pasted by a read-only macro (`a##cy`); the name `q`
/// is in the read-only body (P1 first): `S1`.
#[test]
fn own_g_readonly_paste_name_in_body_is_s1() {
    let m = "#pragma once\n#define DEFP(a) int a##cy::q() { return 1; }\n";
    let a = a_cpp(Some("dep/m.h"), "", "DEFP(lega)");
    let files = [("api.h", API), ("dep/m.h", m), ("a.cpp", a.as_str())];
    let r = run("own_g_c10c", &files, &one("a.cpp"), "");
    assert_eq!(r.reasons("legacy::q()"), vec![StayReason::S1Dependency], "{}", r.summary());
    assert!(!r.stays("legacy::mv()"), "{}", r.summary());
}

const C11_GEN: &str = "#pragma once\n\
                       #define GEN_DECLS namespace legacy { int g(); }\n\
                       #define LEGACY_NAME legacy\n";
const C11_A_H: &str = "#pragma once\n#include \"gen/m.h\"\nGEN_DECLS\n\
                       namespace LEGACY_NAME { int h(); }\n\
                       namespace legacy { inline int mv() { return 2; } inline int use() { return $(g|legacy::g)() + $(h|legacy::h)(); } }\n";
const C11_A_CPP: &str = "#include \"a.h\"\nint main() { return $(legacy::use|legacy::use)(); }\n";

/// A macro of a generated, read-only file that spells only the keyword (`#define NS
/// namespace`) while the opening's name is an owned file token: the binding token is owned
/// and editable (design 254r §1.2 row 4). An all-movers block moves (its owned name token
/// rewritten); a block split by a pin keeps the macro-spelled header on its stayer and
/// wraps the mover; both verify. No `macro_body` refusal is needed: the header is never
/// rewritten except its owned name token.
#[test]
fn own_g_generated_macro_keyword_only_opening_is_owned_binding() {
    let files = [
        ("gen/m.h", "#pragma once\n#define NS namespace\n"),
        (
            "a.h",
            "#pragma once\n#include \"gen/m.h\"\n\
             NS legacy { inline int k() { return 1; } inline int k2() { return 2; } }\n\
             namespace legacy { inline int use() { return $(k|legacy::k)() + $(k2|legacy::k2)(); } }\n",
        ),
        ("a.cpp", "#include \"a.h\"\nint main() { return $(legacy::use|legacy::use)(); }\n"),
    ];
    let r = run("own_g_kw_only_movers", &files, &one("a.cpp"), "");
    assert_no_refusal(&r);
    assert!(!r.stays("legacy::k()") && !r.stays("legacy::k2()"), "{}", r.summary());

    let r = run("own_g_kw_only_split", &files, &one("a.cpp"), "stay legacy::k\n");
    assert_no_refusal(&r);
    assert_eq!(r.reasons("legacy::k()"), vec![StayReason::S3Policy], "{}", r.summary());
    assert!(!r.stays("legacy::k2()"), "{}", r.summary());
}

/// The §1.3 macro rows whose binding token is spelled in the macro's file: `(row, the
/// macro header's text after `#pragma once`, the owned invocation)`.
const MACRO_ROWS: [(&str, &str, &str); 4] = [
    ("c01", "#define DEF_Q int legacy::q() { return 1; }\n", "DEF_Q"),
    ("c02", "#define LNS legacy::\n", "int LNS q() { return 1; }"),
    ("c03", "#define DEFN(n) int legacy::n() { return 1; }\n", "DEFN(q)"),
    ("c07a", "#define DEFP(a) int a##cy::q() { return 1; }\n", "DEFP(lega)"),
];

/// One include shape of a row: name, header to include, extra macro text,
/// invocation and observer arguments.
type Shape<'a> = (&'a str, Option<&'a str>, String, &'a str, &'a [&'a str]);

/// Class A variant probes (design 254r §1.3, last paragraph): the macro rows with the
/// macro in a read-only header, included, forced (`-include`) and nested one level (an
/// owned macro whose body is the invocation). Where the name `q` is spelled in the
/// read-only body (c01, c07a) P1 decides first: `S1`. Where only the qualifier is (c02,
/// c03: c10, c10b) nothing holds `q` in the fold, and no image is checked.
#[test]
fn own_g_readonly_macro_rows_are_s1_or_not_held() {
    for (row, macros, invocation) in MACRO_ROWS {
        let m = format!("#pragma once\n{macros}");
        let name_in_body = matches!(row, "c01" | "c07a");
        let forced: &[&str] = &["-include", "dep/m.h"];
        let shapes: [Shape<'_>; 3] = [
            ("included", Some("dep/m.h"), String::new(), invocation, &[]),
            ("forced", None, String::new(), invocation, forced),
            ("nested", Some("dep/m.h"), format!("#define WRAP {invocation}\n"), "WRAP", &[]),
        ];
        for (shape, hdr, extra, text, args) in shapes {
            let tag = format!("own_g_ro_{row}_{shape}");
            let a = a_cpp(hdr, &extra, text);
            let files = [("api.h", API), ("dep/m.h", m.as_str()), ("a.cpp", a.as_str())];
            let obs: &[(&str, &[&str])] = &[("a.cpp", args)];
            let r = if name_in_body {
                run(&tag, &files, obs, "")
            } else {
                converge(&tag, &files, obs, "")
            };
            let reasons = r.reasons("legacy::q()");
            if name_in_body {
                assert_eq!(reasons, vec![StayReason::S1Dependency], "{tag}: {}", r.summary());
            } else {
                assert!(
                    !reasons.contains(&StayReason::S1Dependency),
                    "{tag}: {reasons:?}\n{}",
                    r.summary()
                );
            }
            assert!(!r.stays("legacy::mv()"), "{tag}: {}", r.summary());
        }
    }
}

/// c11 (design 254r §1.3): both namespace openings come from a read-only macro: `g`'s name is in the read-only body (P1:
/// `S1`); `h` (defined here, so a mover) has its own name owned inside a
/// read-only-spelled opening: the existing `macro_body` block refusal, whose pin keeps
/// it.
#[test]
fn own_g_readonly_macro_spelled_opening() {
    let a_h = C11_A_H.replace("gen/m.h", "dep/m.h").replace(
        "namespace LEGACY_NAME { int h(); }",
        "namespace LEGACY_NAME { inline int h() { return 3; } }",
    );
    let files = [("dep/m.h", C11_GEN), ("a.h", a_h.as_str()), ("a.cpp", C11_A_CPP)];
    let r = run("own_g_c11_ro", &files, &one("a.cpp"), "");
    assert!(r.reasons("legacy::g()").contains(&StayReason::S1Dependency), "{}", r.summary());
    assert!(r.stays("legacy::h()"), "{}", r.summary());
    assert!(
        r.refused(0, "a.h", BlockRefusalKind::MacroBody),
        "macro_body on the opening:\n{}",
        r.summary()
    );
}

/// Class A probe (a specialization or instantiation target): written at TU scope in a
/// generated, read-only file, qualified through `--from`, the template owned. A class
/// explicit specialization is a unit of the read-only file (`S1`), and its template stays
/// with it (`S7Primary`). A class explicit instantiation is no declaration:
/// `own_g_generated_explicit_instantiation_is_not_held`.
#[test]
fn own_g_generated_tu_scope_spec_target() {
    let api = "#pragma once\nnamespace legacy {\n\
               template <class T> struct KT { int v() { return 1; } };\n\
               template <class T> int kf(T) { return 2; }\nint mv();\n}\n";
    let shapes = [
        ("inst", "template struct legacy::KT<int>;\n", "legacy::KT"),
        (
            "spec",
            "template <> struct legacy::KT<char> { int v() { return 3; } };\n",
            "legacy::KT<char>",
        ),
    ];
    for (shape, inc, held) in shapes {
        let files = [
            ("api.h", api),
            ("gen/inst.inc", inc),
            (
                "a.cpp",
                "#include \"api.h\"\n#include \"gen/inst.inc\"\n\
                 namespace legacy { int mv() { return 2; } }\n\
                 int main() { return $(legacy::KT|legacy::KT)<int>{}.v() + $(legacy::kf|legacy::kf)(1) + $(legacy::mv|legacy::mv)(); }\n",
            ),
        ];
        let r = if shape == "spec" {
            run(&format!("own_g_tu_{shape}"), &files, &one("a.cpp"), "")
        } else {
            converge(&format!("own_g_tu_{shape}"), &files, &one("a.cpp"), "")
        };
        assert_no_refusal(&r);
        if shape == "spec" {
            assert_s1(&r, held);
            // The specialization's template stays with it.
            assert!(r.stays("legacy::KT"), "{shape}: {}", r.summary());
        } else {
            assert!(!r.stays(held), "{shape}: {}", r.summary());
        }
        assert!(!r.stays("legacy::mv()"), "{shape}: {}", r.summary());
    }
}

// ===================================================================================
// Fix round 3 (design 254r2, `docs/design/notes/254r2-own-g.md`): bindings from Kiln's
// declarative rows (§2.2, class A/E), one opening class (§2.3, class E), one derivation
// of a member's units (§3, class B). The C++ of each shape is `254r2-own-g/cxx/`.

/// What the real pipeline (`migrate_driver::run_case`: fold, plan, reduce,
/// apply) did with a case, and clang's verdict on its applied post image.
struct Pipeline {
    _run: common::migrate_driver::CaseResult,
    scratch: case_scratch::Scratch,
    post: BTreeMap<String, Vec<u8>>,
    fold_error: Option<String>,
    accepted: Option<bool>,
    refusals: Vec<String>,
    post_ok: bool,
    report: String,
}

impl Pipeline {
    /// Fails closed (review 254c's `ok_or_closed`): the run stops, the set is not
    /// accepted, or the post does not compile, which `slip verify` rejects. (The driver's
    /// `plan_unit` requalifies no use site, so a mover's outside uses alone make a post
    /// that does not compile: this is the "never accepted" half only, and each such test
    /// also asserts the fold's answer.)
    fn closed(&self) -> bool {
        self.fold_error.is_some() || self.accepted == Some(false) || !self.post_ok
    }

    /// The applied post image of `rel`.
    fn post(&self, rel: &str) -> &str {
        std::str::from_utf8(&self.post[rel]).unwrap()
    }

    fn why(&self) -> String {
        format!(
            "fold_error={:?} accepted={:?} refusals={:?} post_ok={}\n{}",
            self.fold_error, self.accepted, self.refusals, self.post_ok, self.report
        )
    }
}

/// Runs `files` (no `$(…)` marks) through [`common::migrate_driver::run_case`] with the
/// `test.txt` list lines `lists`, then has clang check each of `tus` on the pre image and
/// on the applied post image.
fn pipeline(tag: &str, files: &[(&str, &str)], lists: &str, tus: &[&str]) -> Pipeline {
    pipeline_with(tag, files, lists, tus, &[], None)
}

/// [`pipeline`] with observer arguments and a policy.
fn pipeline_with(
    tag: &str,
    files: &[(&str, &str)],
    lists: &str,
    tus: &[&str],
    args: &[&str],
    policy: Option<&str>,
) -> Pipeline {
    let case =
        case_scratch::Scratch::from_root(common::work_root, &format!("own-g-pipeline-{tag}"))
            .unwrap();
    for (rel, text) in files {
        let p = case.join("pre").join(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(&p, text).unwrap();
    }
    let mut t = String::from("run: migrate --from legacy --to acme\nstate: verified\n");
    t.push_str(lists);
    if !args.is_empty() {
        let _ = writeln!(t, "args: {}", args.join(" "));
    }
    if let Some(p) = policy {
        std::fs::write(case.join("policy.txt"), p).unwrap();
        t.push_str("policy: policy.txt\n");
    }
    for tu in tus {
        let _ = writeln!(t, "tu: {tu}");
    }
    std::fs::write(case.join("test.txt"), t).unwrap();
    let r = common::migrate_driver::run_case(&case).unwrap_or_else(|e| panic!("{tag}: {e}"));
    let post_dir = case.join("applied");
    let mut report = String::new();
    for (rel, bytes) in &r.actual_post {
        let p = post_dir.join(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(&p, bytes).unwrap();
        let _ = writeln!(report, "--- {rel}\n{}", String::from_utf8_lossy(bytes));
    }
    let cc = oracle::oracle();
    let mut post_ok = true;
    for tu in tus {
        let (ok, d) = clang(cc, &case.join("pre"), tu, args);
        assert!(ok, "{tag}: the pre image of {tu} does not compile: {d}");
        let (ok, d) = clang(cc, &post_dir, tu, args);
        post_ok &= ok;
        report.push_str(&d);
    }
    Pipeline {
        scratch: case,
        post: r.actual_post.clone(),
        fold_error: r.fold_error.clone(),
        accepted: r.edit_set.as_ref().map(|e| e.state == slip_model::editset::SetState::Accepted),
        refusals: r.rendered_refusals.iter().cloned().collect(),
        post_ok,
        report,
        _run: r,
    }
}

/// `files` with every `$(spelled|name)` mark replaced by its spelling, for
/// [`pipeline`].
fn plain(files: &[(&str, &str)]) -> Vec<(String, String)> {
    files.iter().map(|&(rel, text)| (rel.to_owned(), strip_marks(text).0)).collect()
}

fn as_refs(v: &[(String, String)]) -> Vec<(&str, &str)> {
    v.iter().map(|(a, b)| (a.as_str(), b.as_str())).collect()
}

const FR_API: &str = "#pragma once\nnamespace legacy { int fr(int); int mv(); }\n";
const FR_A: &str = "#include \"api.h\"\n#include \"gen/f.h\"\n\
                    namespace legacy { int fr(int x) { return x; } int mv() { return 2; } }\n\
                    int main() { return $(legacy::fr|legacy::fr)(1) + $(legacy::mv|legacy::mv)(); }\n";

/// One friend shape of §2.2: `(tag, api.h, the befriending class text written in the
/// generated file, the entity held, a.cpp)`.
type FriendShape = (&'static str, &'static str, &'static str, &'static str, &'static str);

const T_API: &str = "#pragma once\nnamespace legacy { template <class T> int kf(T) { return 2; } \
                     template <class T> struct KT { int m() { return 0; } }; \
                     struct S { int m(); }; int mv(); }\n";
const T_A_MID: &str = "namespace legacy { int S::m() { return 1; } int mv() { return 2; } }\n\
                       int main() { return $(legacy::kf|legacy::kf)(1) + $(legacy::KT|legacy::KT)<int>{}.m() + \
                       $(legacy::S|legacy::S){}.m() + $(legacy::mv|legacy::mv)(); }\n";

fn t_a(header: &str) -> String {
    format!("#include \"api.h\"\n#include \"{header}\"\n{T_A_MID}")
}

/// The friend shapes (design 254r2 §2.2's rows; `cxx/d01`, `d08`, `d09`, `d09b`).
fn friend_shapes() -> Vec<(String, String, String, &'static str, String)> {
    let rows: [FriendShape; 8] = [
        ("tu_class", FR_API, "struct G { friend int legacy::fr(int); };", "legacy::fr(int)", FR_A),
        (
            "tu_class_template",
            FR_API,
            "template <class T> struct GT { friend int legacy::fr(int); };",
            "legacy::fr(int)",
            FR_A,
        ),
        (
            "other_ns_class",
            FR_API,
            "namespace other { struct G { friend int ::legacy::fr(int); }; }",
            "legacy::fr(int)",
            FR_A,
        ),
        ("friend_class", T_API, "struct G { friend struct legacy::S; };", "legacy::S", ""),
        ("friend_member", T_API, "struct G { friend int legacy::S::m(); };", "legacy::S", ""),
        (
            "dependent_friend_member",
            T_API,
            "template <class T> struct G { friend int legacy::KT<T>::m(); };",
            "legacy::KT",
            "",
        ),
        (
            "dependent_friend_fn",
            T_API,
            "template <class T> struct G { friend int legacy::kf<T>(T); };",
            "legacy::kf",
            "",
        ),
        (
            "friend_template_specialization",
            T_API,
            "struct G { friend int legacy::kf<int>(int); };",
            "legacy::kf",
            "",
        ),
    ];
    rows.iter()
        .map(|&(tag, api, class, held, a)| {
            let a = if a.is_empty() { t_a("gen/f.h") } else { a.to_owned() };
            let g = format!("#pragma once\n{class}\n");
            (tag.to_owned(), api.to_owned(), g, held, a)
        })
        .collect()
}

/// The shapes of [`friend_shapes`] whose friend declares a function: a declaration of it.
const FRIEND_FUNCTIONS: [&str; 3] = ["tu_class", "tu_class_template", "other_ns_class"];

/// MF-1 (review 254c, class A/E) and its variants: a qualified friend written in a
/// generated, read-only file names an owned entity through `legacy::`. A friend function is
/// declared by it, and stays (`S1`). The fold does not hold a befriended class, member or
/// template, and the engine writes the set: the read-only text then names what moved. Only
/// `slip verify` refuses that image.
#[test]
fn own_g_generated_qualified_friend() {
    for (tag, api, g, held, a) in friend_shapes() {
        let files = [("api.h", api.as_str()), ("gen/f.h", g.as_str()), ("a.cpp", a.as_str())];
        let r = converge(&format!("own_g_fr3_friend_{tag}"), &files, &one("a.cpp"), "");
        assert_no_refusal(&r);
        if FRIEND_FUNCTIONS.contains(&tag.as_str()) {
            assert_s1(&r, held);
        } else {
            assert!(!r.stays(held), "{tag}: {}", r.summary());
        }
        assert!(!r.stays("legacy::mv()"), "{tag}: {}", r.summary());
    }
}

/// The same friend shapes, each written by a macro of a generated file (`gen/m.h`)
/// expanded in an owned class: the name is spelled in the read-only macro body. A friend
/// function stays (`S1`); for the others the engine refuses the set.
#[test]
fn own_g_generated_qualified_friend_by_generated_macro() {
    for (tag, api, g, held, a) in friend_shapes() {
        let class = g.lines().nth(1).unwrap();
        // `struct G { friend …; };` -> `#define FRIEND friend …;` and `struct G { FRIEND };`
        let open = class.find("friend").unwrap();
        let close = class[open..].find(';').unwrap() + open + 1;
        let m = format!("#pragma once\n#define FRIEND {}\n", &class[open..close]);
        let owned = format!(
            "#pragma once\n#include \"api.h\"\n#include \"gen/m.h\"\n{}FRIEND{}\n",
            &class[..open],
            &class[close..]
        );
        let a = a.replace("#include \"gen/f.h\"", "#include \"f.h\"");
        let files = [
            ("api.h", api.as_str()),
            ("gen/m.h", m.as_str()),
            ("f.h", owned.as_str()),
            ("a.cpp", a.as_str()),
        ];
        let r = converge(&format!("own_g_fr3_friend_mac_{tag}"), &files, &one("a.cpp"), "");
        assert_no_refusal(&r);
        if FRIEND_FUNCTIONS.contains(&tag.as_str()) {
            assert_s1(&r, held);
            assert!(engine(&r).accepted, "{tag}: {:?}", engine(&r).refusals);
        } else {
            assert!(!r.stays(held), "{tag}: {}", r.summary());
            assert!(!engine(&r).accepted, "{tag}: {}", r.summary());
        }
        assert!(!r.stays("legacy::mv()"), "{tag}: {}", r.summary());
    }
}

/// SF-3 (review 254c) and its variants: an explicit instantiation at TU scope in a
/// generated, read-only file, qualified through `legacy::` (`cxx/d02`, `d02b`, `d02c`).
/// The fold does not hold the template, and the engine writes the set: the read-only text
/// then names what moved. Only `slip verify` refuses that image.
#[test]
fn own_g_generated_explicit_instantiation_is_not_held() {
    let api_v = "#pragma once\nnamespace legacy { template <class T> int kf(T) { return 2; } \
                 template <class T> struct KT { int m() { return 0; } }; \
                 struct S { int m(); }; template <class T> T kv = T(1); int mv(); }\n";
    let shapes: [(&str, &str, &str); 6] = [
        ("explicit_args", "template int legacy::kf<int>(int);\n", "legacy::kf"),
        ("deduced", "template int legacy::kf(int);\n", "legacy::kf"),
        ("extern", "extern template int legacy::kf<long>(long);\n", "legacy::kf"),
        ("variable_template", "template int legacy::kv<int>;\n", "legacy::kv"),
        ("class_template", "template struct legacy::KT<int>;\n", "legacy::KT"),
        ("member_of_class_template", "template int legacy::KT<long>::m();\n", "legacy::KT"),
    ];
    for (tag, inc, held) in shapes {
        let a = t_a("gen/inst.inc");
        let files = [("api.h", api_v), ("gen/inst.inc", inc), ("a.cpp", a.as_str())];
        let r = converge(&format!("own_g_fr3_inst_{tag}"), &files, &one("a.cpp"), "");
        assert_no_refusal(&r);
        assert!(!r.stays(held), "{tag}: {}", r.summary());
        assert!(!r.stays("legacy::mv()"), "{tag}: {}", r.summary());
        let p = plain(&files);
        let d =
            pipeline(&format!("own_g_fr3_inst_{tag}"), &as_refs(&p), "readonly: gen\n", &["a.cpp"]);
        assert!(d.closed(), "{tag}: {}", d.why());
        assert_eq!(d.post("gen/inst.inc"), inc, "{tag}: the generated file is never edited");
    }
}

/// `cxx/d03`: unqualified explicit instantiations inside an opening of a generated,
/// read-only file, of templates declared in an owned opening: as
/// `own_g_generated_explicit_instantiation_is_not_held`.
#[test]
fn own_g_generated_unqualified_instantiation_in_generated_root_is_not_held() {
    let inc = "namespace legacy { template int kf<int>(int); template struct KT<int>; }\n";
    let a = t_a("gen/inst.h");
    let files = [("api.h", T_API), ("gen/inst.h", inc), ("a.cpp", a.as_str())];
    let r = converge("own_g_fr3_d03", &files, &one("a.cpp"), "");
    assert_no_refusal(&r);
    assert!(!r.stays("legacy::kf") && !r.stays("legacy::KT"), "{}", r.summary());
    assert!(!r.stays("legacy::mv()"), "{}", r.summary());
    let p = plain(&files);
    let d = pipeline("own_g_fr3_d03", &as_refs(&p), "readonly: gen\n", &["a.cpp"]);
    assert!(d.closed(), "{}", d.why());
    assert_eq!(d.post("gen/inst.h"), inc);
}

/// `cxx/d06`: a generated fragment `int legacy::S::m() {}` included inside an owned
/// opening. The opening's name is owned, but the fragment's own `legacy::` is read-only
/// text. No owned file defines `S::m`, so `S` stays by `S2`. The include of the generated
/// fragment stays in a retained wrap, so `mv` moves.
#[test]
fn own_g_generated_fragment_qualified_through_from_in_owned_opening_stays() {
    let api = "#pragma once\nnamespace legacy { struct S { int m(); }; int mv(); }\n";
    let frag = "int legacy::S::m() { return 2; }\n";
    let a = "#include \"api.h\"\nnamespace legacy {\n#include \"gen/frag.inc\"\nint mv() { return 1; }\n}\n\
             int main() { return $(legacy::S|legacy::S){}.m() + $(legacy::mv)(); }\n";
    let files = [("api.h", api), ("gen/frag.inc", frag), ("a.cpp", a)];
    let r = run("own_g_fr3_d06", &files, &one("a.cpp"), "");
    assert_eq!(r.rounds.len(), 1, "{}", r.summary());
    assert_eq!(r.reasons("legacy::S"), vec![StayReason::S2DeclaredOnly], "{}", r.summary());
    assert!(!r.stays("legacy::mv()"), "{}", r.summary());
    assert_eq!(post(&r, "gen/frag.inc"), frag);
}

/// `cxx/d07`: a definition in a generated, read-only file qualified through a namespace
/// alias (`int L::q() {}`, `namespace L = legacy;`): `q` is defined there (`S1`), and the
/// alias keeps its target, so the generated line still defines `legacy::q`. Verify lists
/// `changed 1 L` and accepts the observer by outcome (pinned in `relocate_render.p1`).
#[test]
fn own_g_alias_qualified_definition_is_s1() {
    let files = [
        ("api.h", "#pragma once\nnamespace legacy { int q(); int mv(); }\nnamespace L = legacy;\n"),
        ("gen/q.inc", "int L::q() { return 1; }\n"),
        (
            "a.cpp",
            "#include \"api.h\"\n#include \"gen/q.inc\"\nnamespace legacy { int mv() { return 2; } }\n\
             int main() { return $(legacy::q|legacy::q)() + $(legacy::mv|legacy::mv)(); }\n",
        ),
    ];
    let r = run("own_g_fr3_d07", &files, &one("a.cpp"), "");
    assert_s1(&r, "legacy::q()");
    assert!(!r.stays("legacy::mv()"), "{}", r.summary());
    let p = plain(&files);
    let d = pipeline("own_g_fr3_d07", &as_refs(&p), "readonly: gen\n", &["a.cpp"]);
    assert!(d.fold_error.is_none() && d.accepted == Some(true) && d.post_ok, "{}", d.why());
    assert!(d.post("api.h").contains("namespace L = legacy;"), "{}", d.why());
    assert_eq!(exit_of(&d.scratch.join("applied"), &["a.cpp"]), Some(3), "{}", d.why());
}

/// A definition in a generated, read-only file whose qualifier is found through a
/// using-directive (`using namespace legacy; int S::m() {}`): no owned file defines
/// `S::m`, so `S` stays by `S2`, and the image compiles.
#[test]
fn own_g_using_directive_found_qualifier_stays() {
    let files = [
        ("api.h", "#pragma once\nnamespace legacy { struct S { int m(); }; int mv(); }\n"),
        ("gen/m.inc", "using namespace legacy;\nint S::m() { return 1; }\n"),
        (
            "a.cpp",
            "#include \"api.h\"\n#include \"gen/m.inc\"\nnamespace legacy { int mv() { return 2; } }\n\
             int main() { return $(legacy::S|legacy::S){}.m() + $(legacy::mv|legacy::mv)(); }\n",
        ),
    ];
    let r = run("own_g_fr3_usingdir", &files, &one("a.cpp"), "");
    assert_eq!(r.reasons("legacy::S"), vec![StayReason::S2DeclaredOnly], "{}", r.summary());
    assert!(!r.stays("legacy::mv()"), "{}", r.summary());
    let p = plain(&files);
    let d = pipeline("own_g_fr3_usingdir", &as_refs(&p), "readonly: gen\n", &["a.cpp"]);
    assert!(d.fold_error.is_none() && d.accepted == Some(true) && d.post_ok, "{}", d.why());
}

const Q_TAIL: &str = "namespace legacy { int mv() { return 2; } }\n\
                      int main() { return $(legacy::q|legacy::q)() + $(legacy::mv|legacy::mv)(); }\n";

/// SF-5 (review 254c's M18 probe): what holds `q` is where its own name is spelled, not
/// where the qualifier is. The name in a generated, read-only macro body: `S1`, also with
/// an owned qualifier passed through two generated macros. The name in an owned macro body
/// whose qualifier is an argument written, or pasted from tokens written, in a read-only
/// body: nothing holds `q`, and the engine refuses the set.
#[test]
fn own_g_arg_through_two_generated_macros_spelled_at_spelling() {
    let rows: [(&str, &str, &str, &str, bool); 4] = [
        (
            "two_generated_owned_arg",
            "#define INNER(n) int n::q() { return 1; }\n#define OUTER(n) INNER(n)\n",
            "",
            "OUTER(legacy)",
            true,
        ),
        (
            "arg_written_in_generated_body",
            "#define CALLQ DEFQ(legacy)\n",
            "#define DEFQ(ns) int ns::q() { return 1; }\n",
            "CALLQ",
            false,
        ),
        (
            "arg_in_generated_body_two_owned",
            "#define CALLQ OUT2(legacy)\n",
            "#define IN2(ns) int ns::q() { return 1; }\n#define OUT2(ns) IN2(ns)\n",
            "CALLQ",
            false,
        ),
        (
            "pasted_by_owned_from_generated_args",
            "#define CALLP CATQ(lega, cy)\n",
            "#define CATQ(a, b) int a##b::q() { return 1; }\n",
            "CALLP",
            false,
        ),
    ];
    for (tag, gtxt, owned, inv, held) in rows {
        let m_h = format!("#pragma once\n{gtxt}");
        let a_cpp = format!("#include \"api.h\"\n#include \"gen/m.h\"\n{owned}{inv}\n{Q_TAIL}");
        let files = [("api.h", API), ("gen/m.h", m_h.as_str()), ("a.cpp", a_cpp.as_str())];
        let t = format!("own_g_fr3_arg_{tag}");
        if held {
            // Rendered, clang-checked and (verify target) verified.
            let r = run(&t, &files, &one("a.cpp"), "");
            assert_no_refusal(&r);
            assert_s1(&r, "legacy::q()");
            assert!(!r.stays("legacy::mv()"), "{tag}: {}", r.summary());
            assert_eq!(post(&r, "gen/m.h"), m_h, "{tag}");
        } else {
            let r = converge(&t, &files, &one("a.cpp"), "");
            assert!(
                !r.reasons("legacy::q()").contains(&StayReason::S1Dependency),
                "{tag}: {}",
                r.summary()
            );
            let p = plain(&files);
            let d = pipeline(&t, &as_refs(&p), "readonly: gen\n", &["a.cpp"]);
            assert!(!engine(&r).accepted, "{tag}: {}", r.summary());
            assert!(d.closed(), "{tag}: {}", d.why());
        }
    }
}

/// SF-5 (review 254c's M19 probe): a two-component `--from` (`a::legacy`) with one
/// binding token read-only and one owned. Only the last component is rewritten: read-only,
/// it is the block's `macro_body` refusal, whose pin keeps `g`; owned, the block moves.
#[test]
fn own_g_two_component_from_mixed_binding() {
    let rule = MigrateRule::parse("a::legacy", "a::acme").unwrap();
    let shapes = [
        (
            "inner_generated",
            "#pragma once\n#define LEG legacy\n",
            "#pragma once\n#include \"gen/m.h\"\nnamespace a { namespace LEG { inline int g() { return 1; } } }\n\
             namespace a { namespace legacy { inline int mv() { return 2; } } }\n",
        ),
        (
            "outer_generated",
            "#pragma once\n#define OUTA a\n",
            "#pragma once\n#include \"gen/m.h\"\nnamespace OUTA { namespace legacy { inline int g() { return 1; } } }\n\
             namespace a { namespace legacy { inline int mv() { return 2; } } }\n",
        ),
        (
            "nested_def_generated_inner",
            "#pragma once\n#define LEG legacy\n",
            "#pragma once\n#include \"gen/m.h\"\nnamespace a::LEG { inline int g() { return 1; } }\n\
             namespace a { namespace legacy { inline int mv() { return 2; } } }\n",
        ),
    ];
    for (tag, gtxt, a_h) in shapes {
        let files = [
            ("gen/m.h", gtxt),
            ("a.h", a_h),
            (
                "a.cpp",
                "#include \"a.h\"\nint main() { return $(a::legacy::g|a::legacy::g)() + $(a::legacy::mv|a::legacy::mv)(); }\n",
            ),
        ];
        let t = format!("own_g_fr3_two_{tag}");
        let obs = one("a.cpp");
        let r = converge_fx(&t, Fixture::build_rule(&t, &rule, &files, &obs), "");
        if tag == "outer_generated" {
            assert_no_refusal(&r);
            assert!(!r.stays("a::legacy::g()"), "{tag}: {}", r.summary());
        } else {
            assert!(r.stays("a::legacy::g()"), "{tag}: {}", r.summary());
            assert!(r.refused(0, "a.h", BlockRefusalKind::MacroBody), "{tag}: {}", r.summary());
        }
        assert!(!r.stays("a::legacy::mv()"), "{tag}: {}", r.summary());
    }
}

/// Fix round 3, own variant of SF-5 for B-qual (design 254r2 §2.2): a qualified definition at TU scope under
/// a two-component `--from` (`a::legacy`) whose qualifier is written half by a generated
/// file's macro, half in the owned file, with no enclosing opening. Nothing holds `g` in
/// the fold, and the engine refuses the set.
#[test]
fn own_g_two_component_from_mixed_qualifier() {
    let rule = MigrateRule::parse("a::legacy", "a::acme").unwrap();
    let shapes = [
        (
            "inner_generated",
            "#pragma once\n#define LEG legacy\n",
            "int a::LEG::g() { return 1; }\n",
        ),
        (
            "outer_generated",
            "#pragma once\n#define OUTA a\n",
            "int OUTA::legacy::g() { return 1; }\n",
        ),
    ];
    let a_h = "#pragma once\nnamespace a { namespace legacy { int g(); inline int mv() { return 2; } } }\n";
    for (tag, gtxt, def) in shapes {
        let a_cpp = format!(
            "#include \"gen/m.h\"\n#include \"a.h\"\n{def}\
             int main() {{ return $(a::legacy::g|a::legacy::g)() + $(a::legacy::mv|a::legacy::mv)(); }}\n"
        );
        let files = [("gen/m.h", gtxt), ("a.h", a_h), ("a.cpp", a_cpp.as_str())];
        let t = format!("own_g_fr3_twoq_{tag}");
        let obs = one("a.cpp");
        let r = converge_fx(&t, Fixture::build_rule(&t, &rule, &files, &obs), "");
        assert_no_refusal(&r);
        assert!(!r.stays("a::legacy::g()"), "{tag}: {}", r.summary());
        assert!(!engine(&r).accepted, "{tag}: {}", r.summary());
        assert!(!r.stays("a::legacy::mv()"), "{tag}: {}", r.summary());
    }
}

/// Fix round 3 (design 254r2 §3, M31 per call site): an anonymous union's object is a
/// unit `member_units` writes at every traversal site that can see one. A
/// namespace-scope anonymous union is always TU-local.
///
/// - Pass 3a's `#include` site (the union in a file included inside the opening) and
///   Pass 3b's foreign site (the union's two ends in different files, MF-G1: recorded
///   at its home in `x.h`): the unit's id is scoped by another file than the opening's,
///   and the unit carries that file (`spec/landed/migrate/WP-988.md`; the extract failed
///   closed before, `unnamed_scope`). It is exported to `local_kept` with that file.
///   Without the object's unit nothing is recorded there.
/// - Pass 3a's direct site with the union's members in an included file (both ends in
///   `x.h`): the object stays by policy, is extracted as one TU-local unnamed unit, and
///   is exported to `local_kept`, never to `kept`; the image is checked (`run`).
#[test]
fn own_g_anon_union_object_unit_at_include_and_foreign_sites() {
    let m = "#include \"x.h\"\nint use() { return $(legacy::au) + $(legacy::moved_fn)(); }\n";
    let tail = "inline int moved_fn() { return 7; }\n}\n";

    let x = format!("#pragma once\nnamespace legacy {{\n#include \"u.inc\"\n{tail}");
    let include = vec![("x.h", x), ("u.inc", "static union { int au; float af; };\n".to_owned())];
    let x = format!(
        "#pragma once\nnamespace legacy {{\n#include \"u_open.inc\"\nint au; float af;\n\
         #include \"u_close.inc\"\n{tail}"
    );
    let foreign = vec![
        ("x.h", x),
        ("u_open.inc", "static union {\n".to_owned()),
        ("u_close.inc", "};\n".to_owned()),
    ];
    for (tag, scope, mut files) in
        [("include", "u.inc", include), ("foreign", "u_open.inc", foreign)]
    {
        files.push(("m.cpp", m.to_owned()));
        let refs: Vec<(&str, &str)> =
            files.iter().map(|(rel, text)| (*rel, text.as_str())).collect();
        let r = run(&format!("own_g_fr3_au_{tag}"), &refs, &one("m.cpp"), "stay legacy::au\n");
        assert!(r.stays("legacy::au"), "{tag}: {}", r.summary());
        assert_eq!(foreign_scopes(&r.fx), [scope], "{tag}");
        let local = &r.out.stay_set.local_kept;
        assert!(local.iter().any(|lr| lr.file.ends_with(scope.as_bytes())), "{tag}: {local:?}");
    }

    let x = format!(
        "#pragma once\nnamespace legacy {{\nstatic union {{\n#include \"u.inc\"\n}};\n{tail}"
    );
    let files = [("x.h", x.as_str()), ("u.inc", "int au; float af;\n"), ("m.cpp", m)];
    let r = run("own_g_fr3_au_direct_inc_members", &files, &one("m.cpp"), "stay legacy::au\n");
    assert!(r.stays("legacy::au"), "{}", r.summary());
    let units = extracted_unnamed_units(&r.fx);
    let local: Vec<Digest> =
        units.iter().filter(|u| u.1 & UnnamedUnit::TU_LOCAL != 0).map(|u| u.0).collect();
    assert_eq!(local.len(), 1, "{units:?}");
    assert!(!r.out.stay_set.kept.contains(&local[0]), "{}", r.summary());
    assert!(
        r.out.stay_set.local_kept.iter().any(|lr| lr.key == local[0]),
        "{:?}",
        r.out.stay_set.local_kept
    );
}

/// MF-2 (review 254c): an opening written in a generated, read-only file whose name comes
/// from an owned or a read-only macro (`cxx/d04`). `h2` is declared there, so it is `S1`.
/// `a.cpp`'s opening holds `h2`'s definition beside the mover `mv` and is renamed with the
/// plain wrap of `h2`'s run (WP-300): the definition stays in `legacy` beside its
/// declaration.
fn generated_file_opening_named_by(tag: &str, mac_file: &str, lists: &str) {
    let macro_text = "#pragma once\n#define LNAME legacy\n";
    let g = format!("#pragma once\n#include \"{mac_file}\"\nnamespace LNAME {{ int h2(); }}\n");
    let files = [
        (mac_file, macro_text),
        ("gen/x.h", g.as_str()),
        (
            "a.cpp",
            "#include \"gen/x.h\"\nnamespace legacy { int h2() { return 1; } int mv() { return 2; } }\n\
             int main() { return $(legacy::h2|legacy::h2)() + $(legacy::mv|legacy::mv)(); }\n",
        ),
    ];
    let r = run(tag, &files, &one("a.cpp"), "");
    assert_no_refusal(&r);
    assert_eq!(r.reasons("legacy::h2()"), vec![StayReason::S1Dependency], "{}", r.summary());
    assert_s1(&r, "legacy::h2()");
    assert!(!r.stays("legacy::mv()"), "{}", r.summary());
    assert_eq!(post(&r, "gen/x.h"), g);
    assert_eq!(post(&r, mac_file), macro_text);
    let p = plain(&files);
    let d = pipeline(tag, &as_refs(&p), lists, &["a.cpp"]);
    assert!(d.fold_error.is_none() && d.accepted == Some(true) && d.post_ok, "{tag}: {}", d.why());
    assert_eq!(
        d.post("a.cpp"),
        "#include \"gen/x.h\"\nnamespace acme { } namespace legacy { int h2() { return 1; } } \
         namespace acme { int mv() { return 2; } }\nint main() { return legacy::h2() + acme::mv(); }\n",
        "{tag}"
    );
}

#[test]
fn own_g_generated_file_opening_named_by_owned_macro_is_s1() {
    generated_file_opening_named_by("own_g_fr3_d04_owned", "n.h", "readonly: gen\n");
}

#[test]
fn own_g_generated_file_opening_named_by_readonly_macro_is_s1() {
    generated_file_opening_named_by(
        "own_g_fr3_d04_ro",
        "dep/n.h",
        "readonly: gen\nreadonly: dep\n",
    );
}

const OPEN_LEGACY: &str = "#pragma once\n#define OPEN_LEGACY namespace legacy {\n";

/// Review 254b's driver probe: an owned macro writes a generated, read-only file's opening
/// and an owned file's (`Owned(Uneditable)` in `a.cpp`). Through the real pipeline: no
/// fold error, the post compiles.
#[test]
fn own_g_drv_owned_macro_opens_generated_root() {
    let files = [
        ("own_mac.h", OPEN_LEGACY),
        ("gen/g.h", "#pragma once\n#include \"own_mac.h\"\nOPEN_LEGACY int g(); }\n"),
        (
            "a.cpp",
            "#include \"gen/g.h\"\nOPEN_LEGACY int g() { return 1; } int mv() { return 2; } }\n\
             int main() { return legacy::g() + legacy::mv(); }\n",
        ),
    ];
    let d = pipeline("own_g_fr3_drv_open", &files, "readonly: gen\n", &["a.cpp"]);
    assert!(d.fold_error.is_none() && d.post_ok, "{}", d.why());
    assert_eq!(d.post("gen/g.h"), files[1].1);
}

/// The same owned macro used by a mover-only owned block (`b.h`) and by the generated
/// file's opening.
#[test]
fn own_g_drv_owned_macro_shared_with_generated_root_movers_only() {
    let files = [
        ("own_mac.h", OPEN_LEGACY),
        ("gen/g.h", "#pragma once\n#include \"own_mac.h\"\nOPEN_LEGACY int g(); }\n"),
        (
            "b.h",
            "#pragma once\n#include \"own_mac.h\"\nOPEN_LEGACY inline int mv() { return 2; } }\n",
        ),
        (
            "a.cpp",
            "#include \"gen/g.h\"\n#include \"b.h\"\nnamespace legacy { int g() { return 1; } }\n\
             int main() { return legacy::g() + legacy::mv(); }\n",
        ),
    ];
    let d = pipeline("own_g_fr3_drv_shared", &files, "readonly: gen\n", &["a.cpp"]);
    assert!(d.fold_error.is_none() && d.post_ok, "{}", d.why());
    assert_eq!(d.post("gen/g.h"), files[1].1);
}

/// What a cell of §2.3's table does to the unit `u` its opening declares.
#[derive(Clone, Copy, Debug)]
enum CellAnswer {
    /// The name is read-only text in an owned file: the block's `macro_body` refusal pins `u`.
    Pinned,
    /// A unit declared in a read-only file: `S1` (P1), whatever the opening's class.
    S1,
    /// `Owned(Editable)`: planned; `u` moves.
    Moves,
    /// `Owned(Uneditable)`: a checked Rule M cut moves `u` in file text.
    RuleM,
}

/// `own_g_opening_class_table`'s fixtures: `(cell, its answer, files)`, the opening's
/// file last; `u` is declared in the opening and defined in an owned opening of `a.cpp`.
/// `N` is the class of the name token (`legacy`, `LNAME` from `gen/m.h` = read-only, from
/// `n.h` = an owned macro body, i.e. uneditable; `nm.inc` = an owned file token included
/// between `namespace` and `{`); `W` is the class of the file holding the opening.
/// One cell: its tag, its answer and its files.
type Cell = (&'static str, CellAnswer, Vec<(&'static str, String)>);

fn cells() -> Vec<Cell> {
    const BODY: &str = "{ int u(); }\n";
    let ro_mac = ("gen/m.h", "#pragma once\n#define LNAME legacy\n".to_owned());
    let ow_mac = ("n.h", "#pragma once\n#define LNAME legacy\n".to_owned());
    let nm = ("nm.inc", "legacy\n".to_owned());
    let by_mac = |m: &str, at: &'static str| {
        (at, format!("#pragma once\n#include \"{m}\"\nnamespace LNAME {BODY}"))
    };
    let by_inc =
        |at: &'static str| (at, format!("#pragma once\nnamespace\n#include \"nm.inc\"\n{BODY}"));
    let plain_at = |at: &'static str| (at, format!("#pragma once\nnamespace legacy {BODY}"));
    vec![
        ("readonly_owned", CellAnswer::Pinned, vec![ro_mac.clone(), by_mac("gen/m.h", "h.h")]),
        ("readonly_readonly", CellAnswer::S1, vec![ro_mac, by_mac("gen/m.h", "dep/h.h")]),
        ("editable_owned", CellAnswer::Moves, vec![plain_at("h.h")]),
        ("editable_readonly", CellAnswer::S1, vec![nm, by_inc("dep/h.h")]),
        ("uneditable_owned", CellAnswer::RuleM, vec![ow_mac.clone(), by_mac("n.h", "h.h")]),
        ("uneditable_readonly", CellAnswer::S1, vec![ow_mac, by_mac("n.h", "dep/h.h")]),
    ]
}

/// Design 254r2 §2.3 (class E): one fixture per cell of the opening-class table (`N` ×
/// `W`, the `Owned` and `ReadOnly` columns; the `NoFile` column is the unit test
/// `ownership::tests::opening_table_is_the_design_table`), each asserting the unit's
/// answer: `Owned(Editable)` → moves; `Owned(Uneditable)` → Rule M; an owned file's
/// opening named by read-only text → pinned; Foreign or a read-only file → `S1` (a unit
/// declared in a read-only file is P1's).
#[test]
fn own_g_opening_class_table() {
    for (cell, answer, mut files) in cells() {
        let hdr = files.last().unwrap().0;
        let a = format!(
            "#include \"{hdr}\"\nnamespace legacy {{ int u() {{ return 1; }} }}\n\
             namespace legacy {{ int mv() {{ return 2; }} }}\n\
             int main() {{ return $(legacy::u|legacy::u)() + $(legacy::mv|legacy::mv)(); }}\n"
        );
        files.push(("a.cpp", a));
        let f: Vec<(&str, &str)> = files.iter().map(|(p, t)| (*p, t.as_str())).collect();
        let tag = format!("own_g_fr3_cell_{cell}");
        let r = match answer {
            CellAnswer::RuleM => converge(&tag, &f, &one("a.cpp"), ""),
            _ => run(&tag, &f, &one("a.cpp"), ""),
        };
        assert!(!r.stays("legacy::mv()"), "{cell}: {}", r.summary());
        match answer {
            CellAnswer::Pinned => {
                assert!(r.stays("legacy::u()"), "{cell}: {}", r.summary());
                assert!(r.refused(0, hdr, BlockRefusalKind::MacroBody), "{cell}: {}", r.summary());
                assert_eq!(&post(&r, "gen/m.h"), &files[0].1, "{cell}");
            }
            CellAnswer::S1 => {
                assert_no_refusal(&r);
                assert_eq!(
                    r.reasons("legacy::u()"),
                    vec![StayReason::S1Dependency],
                    "{cell}: {}",
                    r.summary()
                );
            }
            CellAnswer::Moves => {
                assert_no_refusal(&r);
                assert!(!r.stays("legacy::u()"), "{cell}: {}", r.summary());
            }
            CellAnswer::RuleM => {
                assert_no_refusal(&r);
                assert!(!r.stays("legacy::u()"), "{cell}: {}", r.summary());
                assert_t1_verified(&tag, &r, &["a.cpp"]);
                assert_eq!(engine_text(&r, "n.h"), files[0].1);
                let header = engine_text(&r, hdr);
                assert!(
                    header.contains("namespace LNAME { } namespace acme { int u(); }"),
                    "{header}"
                );
            }
        }
    }
}

/// §2.3's Foreign row, pinned (P1's answer, unchanged by this round): an owned fragment
/// included inside a read-only opening is never planned: the extract
/// fails closed (`unit_unknown`: a unit under `--from` declared in an owned file that is
/// no member of any opening; SF-G2, `render_sfg2_completeness_fails_closed`), whether
/// or not the read-only file declares the unit too. (Design 254r2 §2.3 says
/// `S1Dependency` here and names this test `…_is_s1`; the run says fail-closed, which
/// the name says; reported with fix round 3.)
#[test]
fn own_g_readonly_file_opening_owned_fragment_fails_closed() {
    let a = "#include \"dep/h.h\"\nnamespace legacy { int mv() { return 2; } }\n\
             int main() { return legacy::u() + legacy::mv(); }\n";
    for (shape, dep) in [
        ("fragment_only", "#pragma once\nnamespace legacy {\n#include \"frag.inc\"\n}\n"),
        (
            "declared_in_dep",
            "#pragma once\nnamespace legacy {\nint u();\n#include \"frag.inc\"\n}\n",
        ),
    ] {
        let files =
            [("frag.inc", "inline int u() { return 1; }\n"), ("dep/h.h", dep), ("a.cpp", a)];
        let (_tree, _scratch, e) =
            fold_error(&format!("own_g_fr3_foreign_{shape}"), &files, &one("a.cpp"), "");
        assert!(e.contains("unit_unknown: unit legacy::u()"), "{shape}: {e}");
        assert!(e.contains("recorded as no member of any opening"), "{shape}: {e}");
    }
}

/// §5's variants of `own_g_generated_macro_keyword_only_opening_is_owned_binding`: the
/// keyword from a macro as `inline namespace`, with an attribute, reached by `-include`,
/// and defined in a read-only file. The name token is owned: an
/// all-movers block moves, a block split by a pin keeps the stayer, the macro's file is
/// byte-identical; rendered and verified, and through the real pipeline (no fold
/// error, the post compiles).
#[test]
fn own_g_keyword_only_opening_variants_are_owned_binding() {
    // (tag, macro file, its definition, `#include` it from a.h, observer arguments)
    let rows: [(&str, &str, &str, bool, &[&str]); 4] = [
        ("inline", "gen/m.h", "#define NS inline namespace\n", true, &[]),
        (
            "attribute",
            "gen/m.h",
            "#define NS namespace __attribute__((visibility(\"default\")))\n",
            true,
            &[],
        ),
        ("forced", "gen/m.h", "#define NS namespace\n", false, &["-include", "gen/m.h"]),
        ("readonly", "dep/m.h", "#define NS namespace\n", true, &[]),
    ];
    for (tag, mf, def, inc, args) in rows {
        let mac = format!("#pragma once\n{def}");
        let inc = if inc { format!("#include \"{mf}\"\n") } else { String::new() };
        let a_h = format!(
            "#pragma once\n{inc}NS legacy {{ inline int k() {{ return 1; }} inline int k2() {{ return 2; }} }}\n"
        );
        // An inline namespace's members are named without it (`k()`), as review 254c's
        // probe found; a policy names them so.
        let (a_cpp, k, k2, stay) = if tag == "inline" {
            (
                "#include \"a.h\"\nint main() { return $(legacy::k|k)() + $(legacy::k2|k2)(); }\n",
                "k()",
                "k2()",
                "stay k\n",
            )
        } else {
            (
                "#include \"a.h\"\nint main() { return $(legacy::k|legacy::k)() + $(legacy::k2|legacy::k2)(); }\n",
                "legacy::k()",
                "legacy::k2()",
                "stay legacy::k\n",
            )
        };
        let files = [(mf, mac.as_str()), ("a.h", a_h.as_str()), ("a.cpp", a_cpp)];
        let obs: &[(&str, &[&str])] = &[("a.cpp", args)];
        let t = format!("own_g_fr3_kw_{tag}");
        let r = run(&t, &files, obs, "");
        assert_no_refusal(&r);
        assert!(!r.stays(k) && !r.stays(k2), "{tag}: {}", r.summary());
        assert_eq!(post(&r, mf), mac, "{tag}");

        let r = run(&format!("{t}_split"), &files, obs, stay);
        assert_no_refusal(&r);
        assert_eq!(r.reasons(k), vec![StayReason::S3Policy], "{tag}: {}", r.summary());
        assert!(!r.stays(k2), "{tag}: {}", r.summary());
        assert_eq!(post(&r, mf), mac, "{tag}");

        let lists = if mf.starts_with("dep/") {
            "readonly: gen\nreadonly: dep\n"
        } else {
            "readonly: gen\n"
        };
        let owned_files = plain(&files);
        for (sub, pol) in [("movers", None), ("split", Some(stay))] {
            let d = pipeline_with(
                &format!("{t}_{sub}"),
                &as_refs(&owned_files),
                lists,
                &["a.cpp"],
                args,
                pol,
            );
            assert!(d.fold_error.is_none(), "{tag} {sub}: {}", d.why());
            assert_eq!(d.post(mf), mac, "{tag} {sub}");
        }
    }
}
