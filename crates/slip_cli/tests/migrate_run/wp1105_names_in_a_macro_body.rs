//! WP-1105 (`spec/landed/migrate/WP-1105.md`, `spec/migrate.md` §11.3, §11.5). A base class
//! and a dependent qualified call that a macro body writes. The plan refused both, so the
//! image kept the old root there and did not parse. The judged search now proposes the
//! renamed, rooted qualifier, and only the comparison of the image says whether it is right.
use super::wp438_judge::run_to_end;
use super::wp463_ladders::rows;
use super::wp571_split::{Run, migrate_limited};
use super::wp636_stays::same_value;
use super::*;

const OPTIONS: [&str; 3] = ["--judged-control", "--outcome-digest", "only"];
const STANDARDS: [&str; 2] = ["c++20", "c++23"];
/// The destination has entities already, in the namespaces that arrive too.
const DEP: &str = "#pragma once
namespace acme { struct Dep { int n; }; namespace detail { struct D { }; } namespace inner { struct I { }; } }
";
const CALL: &str = r#"#pragma once
#include "dep/dep.h"
namespace legacy { namespace detail { template <class A, class B> constexpr bool same(A, B) { return sizeof(A) == sizeof(B); } } }
#define STEP(N) if (::legacy::detail::same(&V::N, &D::N)) r += 1;
namespace legacy { template <class D> struct V { int one() { return 1; } int run() { int r = 0; STEP(one) return r; } }; struct W : V<W> { }; }
"#;
const CALL_MAIN: &str = "#include \"h.h\"\nint main() { legacy::W w; return w.run(); }\n";
const BASE: &str = r#"#pragma once
#include "dep/dep.h"
namespace legacy { namespace inner { template <class T> struct Base { virtual int get(T) const { return 1; } virtual ~Base() {} }; struct Plain { int p = 2; }; } }
#define MATCHER(N) template <class T> class N##M : public ::legacy::inner::Base<T> { public: int get(T t) const override { return t + 3; } }; template <class T> inline int N(T t) { return N##M<T>().get(t); }
#define HOLDER(N) struct N : ::legacy::inner::Plain { };
namespace legacy { MATCHER(isA) HOLDER(H) }
namespace other { MATCHER(isB) HOLDER(H) }
"#;
const BASE_MAIN: &str = "#include \"h.h\"
int main() { return legacy::isA(1) + other::isB(1) + legacy::H().p + other::H().p; }
";

/// `text` with `from` written as `to`, which has to be there.
fn with(text: &str, from: &str, to: &str) -> String {
    assert!(text.contains(from), "no {from:?} in {text}");
    text.replace(from, to)
}

/// The image is published, each reader of it accepted, and the program returns `value`
/// before and after, with each compiler. The lines of `#define` that the patch adds.
fn published(tag: &str, standard: &str, (h, main): (&str, &str), value: i32) -> Vec<String> {
    let tag = format!("wp1105-{tag}-{standard}");
    let flags = [&*format!("-std={standard}")];
    let files = [("dep/dep.h", DEP), ("h.h", h)];
    let run: Run = migrate_limited("8", &flags, &tag, main, &files, "", &OPTIONS);
    assert_eq!(run.stop(), "refusal_free", "{tag}: {:?}", run.summary);
    assert!(run.side("stayers").is_empty(), "{tag}: {:?}", run.summary);
    same_value(standard, &run.root, &run.summary, value);
    let defines = run.patch.lines().filter_map(|line| line.strip_prefix('+'));
    defines.filter(|line| line.starts_with("#define")).map(str::to_owned).collect()
}

/// A run that publishes nothing: its summary, and the text of its conflict list.
struct Refused {
    root: case_scratch::Scratch,
    summary: Value,
    list: String,
}

fn refused(tag: &str, standard: &str, dep: &str, (h, main): (&str, &str), value: i32) -> Refused {
    let root = test_root(&format!("wp1105-{tag}-{standard}"));
    let out = root.join("rounds");
    let options = [&OPTIONS[..], &["--rounds-dir", out.to_str().unwrap()]].concat();
    let files = [("dep/dep.h", dep), ("h.h", h)];
    let (code, said, summary) =
        run_to_end(&root, "8", main, "", &files, (&options, standard), |_| {});
    assert_eq!((code, get_str(&summary, "stop_reason")), (1, Some("conflicts")), "{tag}: {said}");
    assert!(!root.join("final.patch").exists(), "{tag}: {said}");
    same_value(standard, &root, &summary, value);
    let list = fs::read_to_string(out.join("conflicts.txt")).unwrap();
    Refused { root, summary, list }
}

impl Refused {
    /// The label of each item of the list, in its order.
    fn labels(&self) -> Vec<&str> {
        let items = self.list.lines().filter(|l| l.split(' ').next().unwrap().len() == 16);
        items.filter_map(|l| Some(l.split_once('(')?.1.split_once(')')?.0)).collect()
    }
}

/// What the first plan says of its refused sites, each once: the cause of a refused site in a
/// replacement list, a note of its claim, and the code of a refused spelling, a report.
fn notes(root: &Path, summary: &Value) -> Vec<String> {
    let store = Store::open(&root.join("store"), Access::Shared).unwrap();
    let plan = Digest::from_hex(get_str(summary, "plan").unwrap()).unwrap();
    let mut all = std::collections::BTreeSet::new();
    for unit in rows(summary, "units") {
        let observer = Digest::from_hex(get_str(unit, "observer").unwrap()).unwrap();
        // Round 0 is the survey, which claims nothing.
        let edits = (0..64).find_map(|round| {
            let bytes = store.read_shard(&plan, Phase::Map, round, &observer).unwrap()?;
            slip_model::Shard::from_bytes(&bytes).unwrap().edits
        });
        let edits = edits.unwrap();
        let reports =
            edits.reports.iter().map(|r| String::from_utf8_lossy(&r.message).into_owned());
        all.extend(reports.filter(|r| r.starts_with("spell_rejected: ")));
        for claim in edits.claims.iter().filter(|c| c.tiers & 4 != 0) {
            all.extend(claim.notes.iter().map(|n| String::from_utf8_lossy(n).into_owned()));
        }
    }
    all.into_iter().collect()
}

const STEP: &str = "#define STEP(N) if (::acme::detail::same(&V::N, &D::N)) r += 1;";

/// §11.5, WP-1105 §1. The call has no function to name, in a template that is instantiated
/// and in one that is not.
#[test]
fn wp1105_a_dependent_call_in_a_body_is_written() {
    let twin = with(CALL, " struct W : V<W> { };", "");
    let twin_main = "#include \"h.h\"\nint main() { return 0; }\n";
    for standard in STANDARDS {
        assert_eq!(published("call", standard, (CALL, CALL_MAIN), 1), [STEP]);
        assert_eq!(published("call-twin", standard, (&twin, twin_main), 0), [STEP]);
    }
}

/// §11.5, WP-1105 §1. A spelling in a body is rooted: it is read at each expansion.
#[test]
fn wp1105_an_unrooted_dependent_call_in_a_body_is_rooted() {
    let h = with(CALL, "::legacy::detail::same", "legacy::detail::same");
    for standard in STANDARDS {
        assert_eq!(published("unrooted", standard, (&h, CALL_MAIN), 1), [STEP]);
    }
}

/// §11.3, WP-1105 §2. A base class, of a template and of a class, that two namespaces expand.
#[test]
fn wp1105_a_base_in_a_body_is_written() {
    for standard in STANDARDS {
        let lines = published("base", standard, (BASE, BASE_MAIN), 12);
        let [matcher, holder] = &lines[..] else { panic!("{lines:?}") };
        assert!(matcher.contains("class N##M : public ::acme::inner::Base<T> {"), "{matcher}");
        assert_eq!(holder, "#define HOLDER(N) struct N : ::acme::inner::Plain { };");
    }
}

/// §11.3, WP-1105 §2. A base that is a member of a class, known or dependent: the edit ends
/// at the class that the namespace holds.
#[test]
fn wp1105_a_base_that_is_a_member_is_written() {
    let head = "#pragma once\n#include \"dep/dep.h\"\n";
    for (tag, h, main, line) in [
        (
            "member",
            "namespace legacy { struct Outer { struct In { int p = 3; }; }; }
#define HOLDER(N) struct N : ::legacy::Outer::In { };
HOLDER(H)
",
            "#include \"h.h\"\nint main() { return H().p; }\n",
            "#define HOLDER(N) struct N : ::acme::Outer::In { };",
        ),
        (
            "dependent-member",
            "namespace legacy { namespace inner { template <class T> struct Base { struct In { int p = 3; }; }; } }
#define HOLDER(N) template <class T> struct N : ::legacy::inner::Base<T>::In { };
HOLDER(H)
",
            "#include \"h.h\"\nint main() { return H<int>().p; }\n",
            "#define HOLDER(N) template <class T> struct N : ::acme::inner::Base<T>::In { };",
        ),
    ] {
        for standard in STANDARDS {
            let lines = published(tag, standard, (&format!("{head}{h}"), main), 3);
            assert_eq!(lines, [line], "{tag}");
        }
    }
}

/// WP-373 §2.1. The `::` of the rooted spelling would join the colon before it.
#[test]
fn wp1105_a_base_right_after_a_colon_is_not_written() {
    let h = "#pragma once
#include \"dep/dep.h\"
namespace legacy { struct B { int b = 4; }; }
#define DERIVE(N) struct N:legacy::B{};
namespace legacy { DERIVE(K) }
";
    let main = "#include \"h.h\"\nint main() { return legacy::K().b; }\n";
    for standard in STANDARDS {
        let run = refused("colon", standard, DEP, (h, main), 4);
        assert_eq!(notes(&run.root, &run.summary), ["spell_rejected: splice_joins_tokens"]);
    }
}

/// WP-1105 §1. The same at a call. The renamed name without its `::` would fit, and is not
/// written: in a body it is right at one expansion and can be wrong at the next.
#[test]
fn wp1105_a_call_right_after_a_colon_is_not_written() {
    let test = "if (::legacy::detail::same(&V::N, &D::N)) r += 1;";
    let colon = "r += sizeof(D) == 0 ? 0:legacy::detail::same(&V::N, &D::N);";
    let h = with(CALL, test, colon);
    for standard in STANDARDS {
        let run = refused("call-colon", standard, DEP, (&h, CALL_MAIN), 1);
        assert_eq!(notes(&run.root, &run.summary), ["spell_rejected: anchor_unnamed"]);
    }
}

/// WP-373 §2 (H5). The new root is a parameter of the macro, or a macro: what the body
/// writes there would be replaced.
#[test]
fn wp1105_a_body_parameter_named_as_the_new_root_holds_the_name() {
    let step = "#define STEP(N) if (::legacy::detail::same(&V::N, &D::N)) r += 1;";
    let parameter = "#define STEP(acme) if (::legacy::detail::same(&V::acme, &D::acme)) r += 1;";
    let call = with(CALL, step, parameter);
    let a_macro = with(CALL, step, &format!("#define acme acme\n{step}"));
    let base = with(BASE, "#define HOLDER(N) struct N :", "#define HOLDER(acme) struct acme :");
    for standard in STANDARDS {
        for (tag, h, main, value) in [
            ("parameter", &call, CALL_MAIN, 1),
            ("macro", &a_macro, CALL_MAIN, 1),
            ("base-parameter", &base, BASE_MAIN, 12),
        ] {
            let run = refused(tag, standard, DEP, (h, main), value);
            assert_eq!(notes(&run.root, &run.summary), ["cause captured"], "{tag}");
        }
    }
}

/// WP-1105. Without the judged search nothing reads the image first, so both names are
/// refused in the body, with the reasons that they had, and what they name stays.
#[test]
fn wp1105_without_the_judged_search_both_names_are_refused() {
    for (tag, h, main, value, why) in [
        ("call", CALL, CALL_MAIN, 1, "spell_rejected: anchor_unnamed"),
        ("base", BASE, BASE_MAIN, 12, "cause declarative"),
    ] {
        for standard in STANDARDS {
            let root = test_root(&format!("wp1105-ladders-{tag}-{standard}"));
            let files = [("dep/dep.h", DEP), ("h.h", h)];
            let options = ["--site-ladders"];
            let (_, said, summary) =
                run_to_end(&root, "8", main, "", &files, (&options, standard), |_| {});
            let patch = fs::read_to_string(root.join("final.patch")).unwrap_or_default();
            assert!(!patch.contains("+#define"), "{tag}: {patch}");
            assert_eq!(notes(&root, &summary), [why], "{tag}: {said}");
            same_value(standard, &root, &summary, value);
        }
    }
}

/// §11.3. A declarator in a body declares, so the claim at its name is refused as before. The
/// plan writes the declarator with its declaration, without a leading `::`, with the name in
/// the body and with the name an argument.
#[test]
fn wp1105_a_redeclaration_in_a_body_keeps_its_guard() {
    let main = "#include \"h.h\"\nint main() { return legacy::f(); }\n";
    for name in ["f", "N"] {
        let h = format!(
            "#pragma once\n#include \"dep/dep.h\"\nnamespace legacy {{ int f(); }}
#define DEF(N) int legacy::{name}() {{ return 1; }}\nDEF(f)\n"
        );
        for standard in STANDARDS {
            let tag = format!("wp1105-redeclaration-{name}-{standard}");
            let flags = [&*format!("-std={standard}")];
            let files = [("dep/dep.h", DEP), ("h.h", &*h)];
            let run = migrate_limited("8", &flags, &tag, main, &files, "", &OPTIONS);
            assert_eq!(run.stop(), "refusal_free", "{tag}: {:?}", run.summary);
            let line = format!("+#define DEF(N) int acme::{name}() {{ return 1; }}\n");
            assert!(run.patch.contains(&line), "{tag}: {}", run.patch);
            assert_eq!(notes(&run.root, &run.summary), ["cause declarative"], "{tag}");
            same_value(standard, &run.root, &run.summary, 1);
        }
    }
}

/// WP-1105 §3. The destination has another `Plain` already: the class that arrives defines
/// it again, and that is the one item.
#[test]
fn wp1105_a_wrong_base_is_refused() {
    let dep =
        format!("{DEP}namespace acme {{ namespace inner {{ struct Plain {{ int p = 7; }}; }} }}\n");
    for standard in STANDARDS {
        let run = refused("taken", standard, &dep, (BASE, BASE_MAIN), 12);
        assert_eq!(run.labels(), ["sema_redefinition"], "{}", run.list);
        assert!(run.list.contains("subject legacy::inner::Plain: moves\n"), "{}", run.list);
        assert!(run.list.contains("other acme::inner::Plain: read_only\n"), "{}", run.list);
    }
}

/// WP-1105 §3. Nothing is defined twice here: the destination specialises the template that
/// arrives, so the new name finds another base, with the value 7.
#[test]
fn wp1105_a_base_that_a_specialisation_replaces_is_refused() {
    let dep = "#pragma once
namespace acme { struct Dep { int n; }; namespace inner { template <class T> struct Base; template <> struct Base<int> { int q = 7; }; } }
";
    let head = "#pragma once
#include \"dep/dep.h\"
namespace legacy { namespace inner { template <class T> struct Base { int q = 1; }; } }
";
    for (tag, rest, main) in [
        (
            "specialised",
            "#define HOLDER(N) struct N : ::legacy::inner::Base<int> { };",
            "#include \"h.h\"\nint main() { return legacy::M().q; }\n",
        ),
        (
            "specialised-dependent",
            "#define HOLDER(N) template <class T> struct N : ::legacy::inner::Base<T> { };",
            "#include \"h.h\"\nint main() { return legacy::M<int>().q; }\n",
        ),
    ] {
        let h = format!("{head}{rest}\nnamespace legacy {{ HOLDER(M) }}\n");
        for standard in STANDARDS {
            let run = refused(tag, standard, dep, (&h, main), 1);
            assert_eq!(run.labels()[0], "denotes_other", "{tag}: {}", run.list);
        }
    }
}

/// WP-1105 §3. The image parses, and a better overload of the destination takes the call:
/// the program would return 0.
#[test]
fn wp1105_a_call_that_the_destination_takes_is_refused() {
    let dep = format!(
        "{DEP}namespace acme {{ namespace detail {{ template <class R, class C, class S, class E> constexpr bool same(R (C::*)(), S (E::*)()) {{ return false; }} }} }}\n"
    );
    for standard in STANDARDS {
        let run = refused("call-taken", standard, &dep, (CALL, CALL_MAIN), 1);
        assert_eq!(run.labels(), ["digest_different"], "{}", run.list);
    }
}

/// A dependent call whose macro also makes a string of it, beside two entities that have
/// nothing to do with it.
const TEXT: &str = r#"#pragma once
#include "dep/dep.h"
int check(const char *text, int value);
#define EXPECT(V) check(#V, V)
namespace legacy { namespace detail { inline int Take(int) { return 3; } inline int Take(long) { return 4; } struct Box { int b = 2; }; } inline int other(int v) { return v + 1; } }
#define EXPECT_TAKE(E) EXPECT(legacy::detail::Take(E))
"#;
const TEXT_MAIN: &str = r#"#include "h.h"
int check(const char *text, int value) { return text[0] ? value : -1; }
template <class T> int d(T v) { return EXPECT_TAKE(v); }
int main() { return d(1) * 10 + legacy::other(1) + legacy::detail::Box().b; }
"#;

/// WP-1105 §1. The text of the string changes with the name, and the program does not depend
/// on it.
#[test]
fn wp1105_a_call_that_its_macro_makes_a_string_of_is_written() {
    for standard in STANDARDS {
        let lines = published("string", standard, (TEXT, TEXT_MAIN), 34);
        assert_eq!(lines, ["#define EXPECT_TAKE(E) EXPECT(::acme::detail::Take(E))"]);
    }
}

/// WP-1105 §5. With `--back-out` a refused call names no site, so everything that its reader
/// reads stays. Before WP-1105 `other` and `Box` were published, and `Take` stayed.
#[test]
fn limit_wp1105_a_refused_call_holds_all_that_its_reader_reads() {
    // A better match for `short`, at the destination.
    let better = "namespace acme { namespace detail { inline int Take(short) { return 9; } } }
template <class T>";
    let main = with(TEXT_MAIN, "template <class T>", better);
    let main = with(&main, "d(1)", "d(short(1))");
    let options = ["--judged-control", "--back-out"];
    let files = [("dep/dep.h", DEP), ("h.h", TEXT)];
    for standard in STANDARDS {
        let root = test_root(&format!("wp1105-step-back-{standard}"));
        let (code, said, summary) =
            run_to_end(&root, "8", &main, "", &files, (&options, standard), |_| {});
        let stop = get_str(&summary, "stop_reason");
        assert_eq!((code, stop), (0, Some("base_verified")), "{said}");
        let patch = fs::read(root.join("final.patch")).unwrap_or_default();
        assert!(patch.is_empty(), "{said}");
        let census = rows(get_field(&summary, "stayer_census").unwrap(), "rows").iter();
        let mut stay: Vec<_> = census.map(|row| get_str(row, "name").unwrap()).collect();
        stay.sort_unstable();
        let take = ["legacy::detail::Take(int)", "legacy::detail::Take(long)"];
        assert_eq!(stay, ["legacy::detail::Box", take[0], take[1], "legacy::other(int)"]);
        same_value(standard, &root, &summary, 34);
    }
}
