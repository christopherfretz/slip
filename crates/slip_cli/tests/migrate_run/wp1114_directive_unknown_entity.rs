//! WP-1114 (`spec/migrate.md` §2.2, `spec/landed/migrate/WP-1114.md`). Beside residents, an
//! entity that is found through a using-directive keeps it only where it is declared in the
//! nominated namespace or below it, and stays. One that a using-declaration there names is
//! declared elsewhere: the plan does not know it, and the directive goes with the names.
use super::conflict_list::{at, items, what};
use super::conflict_resolutions::file;
use super::wp438_judge::run_to_end;
use super::wp571_split::{Run, migrate_limited};
use super::wp636_stays::same_value;
use super::wp1088_directive_under_the_judge::{Item, OPTIONS, judgments, written};
use super::*;

const STANDARDS: [&str; 2] = ["c++20", "c++23"];
/// The default judge, and the digest alone.
const JUDGES: [(&str, &[&str]); 2] = [("default", &["--judged-control"]), ("digest", &OPTIONS)];
const DEP: (&str, &str) = (
    "dep/dep.h",
    "#pragma once
namespace acme { struct Ref { int n; }; template <class T> T *cast(T *p) { return p; } }
",
);
const RES: (&str, &str) = ("res.h", "#pragma once\nnamespace neu { struct Resident {}; }\n");
const BASE: &str = "#pragma once
#include \"dep/dep.h\"
namespace legacy { using acme::Ref; using acme::cast; struct Node { int v = 2; }; }
";
const MAIN: &str = "#include \"res.h\"
#include \"base.h\"
using namespace legacy;
int main() { Ref r{1}; Node n; return r.n + cast(&n)->v - 3; }
";

/// Nothing but the first image is asked about.
fn run(tag: &str, to: &str, main: &str, files: &[(&str, &str)], steps: &str) -> [Run; 2] {
    let res = format!("#pragma once\nnamespace {to} {{ struct Resident {{}}; }}\n");
    let files = [&[DEP, ("res.h", res.as_str())], files].concat();
    let options = [&OPTIONS[..], &["--from", "legacy", "--to", to]].concat();
    STANDARDS.map(|standard| {
        let (tag, flag) = (format!("wp1114-{tag}-{standard}"), format!("-std={standard}"));
        let run = migrate_limited("1", &[&flag], &tag, main, &files, steps, &options);
        assert_eq!(run.stop(), "refusal_free", "{tag}: {:?}", run.summary);
        assert_eq!(judgments(&run.summary), 1, "{tag}: {:?}", run.summary);
        same_value(standard, &run.root, &run.summary, 0);
        run
    })
}

/// The first image is published, and its lines of `m.cpp` are `want`.
fn published(tag: &str, main: &str, files: &[(&str, &str)], steps: &str, want: &[&str]) {
    for run in run(tag, "neu", main, files, steps) {
        assert_eq!(written(&run, "m.cpp"), want, "{tag}: {}", run.patch);
    }
}

/// D1. Before, the directive was kept for `acme::Ref` and `acme::cast`, and the first image
/// ended with `expected namespace name`. Only a second one had the new name.
#[test]
fn wp1114_an_entity_that_a_using_declaration_names_keeps_no_directive() {
    published("d1", MAIN, &[("base.h", BASE)], "", &["using namespace neu;"]);
}

/// D1, where the destination is the namespace that declares the two.
#[test]
fn wp1114_an_entity_of_the_destination_keeps_no_directive() {
    for run in run("d1-to", "acme", MAIN, &[("base.h", BASE)], "") {
        assert_eq!(written(&run, "m.cpp"), ["using namespace acme;"], "{}", run.patch);
    }
}

/// D2. No owned file has a resident of the destination, so nothing of this is asked.
#[test]
fn wp1114_without_a_resident_the_directive_goes_as_before() {
    let options = [&OPTIONS[..], &["--from", "legacy", "--to", "acme"]].concat();
    let files = [DEP, ("res.h", "#pragma once\n"), ("base.h", BASE)];
    for standard in STANDARDS {
        let (tag, flag) = (format!("wp1114-d2-{standard}"), format!("-std={standard}"));
        let run = migrate_limited("1", &[&flag], &tag, MAIN, &files, "", &options);
        assert_eq!((run.stop(), judgments(&run.summary)), ("refusal_free", 1), "{tag}");
        assert_eq!(written(&run, "m.cpp"), ["using namespace ::acme;"], "{}", run.patch);
        same_value(standard, &run.root, &run.summary, 0);
    }
}

/// D3. The second directive finds its namespace through the first and needs no new text.
/// Before, neither named a namespace in the first image.
#[test]
fn wp1114_a_directive_found_through_the_first_follows_it() {
    let base =
        format!("{BASE}namespace legacy {{ namespace sub {{ struct S {{ int v = 1; }}; }} }}\n");
    let main = "#include \"res.h\"
#include \"base.h\"
using namespace legacy;
using namespace sub;
int main() { Ref r{1}; S s; return r.n + s.v - 2; }
";
    published("d3", main, &[("base.h", &base)], "", &["using namespace neu;"]);
}

/// Ten names more, so that the record's sample of what is declared before the directive,
/// which has eight, is full without the part that stays.
const NAMES: &str = "namespace legacy {
struct N1 {}; struct N2 {}; struct N3 {}; struct N4 {}; struct N5 {};
struct N6 {}; struct N7 {}; struct N8 {}; struct N9 {}; struct N10 {};
}
";

/// `m.cpp` also calls `name`, which the read-only `text` declares in the old namespace:
/// first of its names, or after ten others. The directive stays for it.
fn kept_for(tag: &str, text: &str, name: &str) {
    let head = "#pragma once\n#include \"dep/dep.h\"\n";
    let base = BASE.strip_prefix(head).unwrap();
    let main = MAIN.replace("- 3;", &format!("- 3 + {name}();"));
    let want = format!(
        "int main() {{ ::neu::Ref r{{1}}; ::neu::Node n; return r.n + ::neu::cast(&n)->v - 3 + {name}(); }}"
    );
    for (at, first, last) in [("first", "", NAMES), ("eleventh", NAMES, "")] {
        let base = format!("{head}{first}#include \"dep/old.h\"\n{last}{base}");
        let files = [("dep/old.h", text), ("base.h", base.as_str())];
        published(&format!("{tag}-{at}"), &main, &files, "", &[&want]);
    }
}

/// K1. Control: the part that stays is declared in the nominated namespace.
#[test]
fn wp1114_a_stayer_of_the_nominated_namespace_keeps_the_directive() {
    let old = "#pragma once\nnamespace legacy { inline int old() { return 0; } }\n";
    kept_for("k1", old, "old");
}

/// K2. Control: the same with C linkage. The plan does not know it. That it is declared
/// under the old root is what the front end's list says.
#[test]
fn wp1114_an_unknown_entity_of_the_nominated_namespace_keeps_the_directive() {
    let old = "#pragma once
namespace legacy { extern \"C\" int c_old(void); }
extern \"C\" inline int c_old(void) { return 0; }
";
    kept_for("k2", old, "c_old");
}

/// K3. Control: a step keeps an entity of the nominated namespace, or the using-declaration
/// there.
#[test]
fn wp1114_what_a_step_keeps_keeps_the_directive() {
    let line = "int main() { ::neu::Ref r{1}; Node n; return r.n + ::neu::cast(&n)->v - 3; }";
    published("k3", MAIN, &[("base.h", BASE)], "stay legacy::Node\n", &[line]);
    let line = "int main() { Ref r{1}; ::neu::Node n; return r.n + ::neu::cast(&n)->v - 3; }";
    published("k3-using", MAIN, &[("base.h", BASE)], "stay legacy::Ref\n", &[line]);
}

const NAMED: &str = "#pragma once
#include \"dep/dep.h\"
namespace legacy { using acme::Ref; }
";
const NAMED_BASE: &str = "#pragma once
#include \"dep/named.h\"
namespace legacy { struct Node { int v = 2; }; }
";

/// Control: the using-declaration is read-only and so stays, in the root or below it.
#[test]
fn wp1114_a_read_only_using_declaration_keeps_the_directive() {
    let main = MAIN.replace("cast(&n)->v", "n.v");
    let files = [("dep/named.h", NAMED), ("base.h", NAMED_BASE)];
    let line = "int main() { Ref r{1}; ::neu::Node n; return r.n + n.v - 3; }";
    published("named", &main, &files, "", &[line]);
    let below = |text: &str| {
        text.replace("legacy {", "legacy { namespace tools {").replace("; }\n", "; } }\n")
    };
    let (named, base) = (below(NAMED), below(NAMED_BASE));
    let files = [("dep/named.h", named.as_str()), ("base.h", base.as_str())];
    let main = main.replace("namespace legacy", "namespace legacy::tools");
    let line = "int main() { Ref r{1}; ::neu::tools::Node n; return r.n + n.v - 3; }";
    published("named-below", &main, &files, "", &[line]);
}

/// Control: what `m.cpp` finds through the directive is a namespace that stays.
#[test]
fn wp1114_a_namespace_that_stays_keeps_the_directive() {
    let old = "#pragma once
#include \"dep/dep.h\"
namespace legacy { namespace sub { using acme::Ref; } }
";
    let base = BASE.replace("dep/dep.h", "dep/old.h");
    let main = MAIN.replace("cast(&n)->v - 3", "n.v - 3 + sub::Ref{0}.n");
    let files = [("dep/old.h", old), ("base.h", base.as_str())];
    let line =
        "int main() { ::neu::Ref r{1}; ::neu::Node n; return r.n + n.v - 3 + sub::Ref{0}.n; }";
    published("namespace", &main, &files, "", &[line]);
}

/// Control: the front end's list is not exact, for the comparison that the compiler writes.
/// It could miss the read-only using-declaration. The directive is kept, as before.
#[test]
fn wp1114_a_list_that_is_not_exact_keeps_the_directive() {
    let app = "#pragma once
struct V { int x; };
namespace legacy { constexpr bool operator==(V, long) { return false; } }
namespace app { struct W {}; constexpr bool operator==(W, W) { return true; } }
";
    let main = "#include \"res.h\"
#include \"base.h\"
#include \"app.h\"
namespace { using namespace legacy; }
struct P { app::W w; constexpr bool operator==(const P &) const = default; };
int main() { Ref r{1}; Node n; return r.n + n.v - 3 + (P{} == P{} ? 0 : 1); }
";
    let files = [("dep/named.h", NAMED), ("base.h", NAMED_BASE), ("app.h", app)];
    let line =
        "int main() { Ref r{1}; ::neu::Node n; return r.n + n.v - 3 + (P{} == P{} ? 0 : 1); }";
    published("not-exact", main, &files, "", &[line]);
}

const BELOW: &str = "#pragma once
namespace legacy { struct Node { int v = 2; }; }
namespace legacy { namespace sub { using legacy::Node; struct S { int v = 1; }; } }
";

/// A stayer of the root is found through a directive of a namespace below it. Nothing of
/// that namespace stays, so the directive goes. Before, it was kept.
#[test]
fn wp1114_a_stayer_outside_the_nominated_namespace_keeps_no_directive() {
    let main = "#include \"res.h\"
#include \"base.h\"
using namespace legacy::sub;
int main() { Node n; S s; return n.v + s.v - 3; }
";
    let want = ["using namespace neu::sub;"];
    published("outside", main, &[("base.h", BELOW)], "stay legacy::Node\n", &want);
}

/// Control: the stayer is declared below the nominated namespace.
#[test]
fn wp1114_a_stayer_below_the_nominated_namespace_keeps_the_directive() {
    let main = "#include \"res.h\"
#include \"base.h\"
using namespace legacy;
int main() { Node n; sub::S s; return n.v + s.v - 3; }
";
    let want = ["int main() { ::neu::Node n; sub::S s; return n.v + s.v - 3; }"];
    published("below", main, &[("base.h", BELOW)], "stay legacy::sub::S\n", &want);
}

/// Nothing is published after the first image, and the list is `want`.
fn refused(tag: &str, res: &str, main: &str, files: &[(&str, &str)], want: &[Item]) {
    let res = format!("#pragma once\nnamespace neu {{ {res} }}\n");
    let files = [&[DEP, ("res.h", res.as_str())], files].concat();
    for standard in STANDARDS {
        refused_by(JUDGES[1], "1", tag, standard, main, &files, want);
    }
}

/// The same, for one judge that may be asked about `limit` images.
fn refused_by(
    (judge, options): (&str, &[&str]),
    limit: &str,
    tag: &str,
    standard: &str,
    main: &str,
    files: &[(&str, &str)],
    want: &[Item],
) {
    let root = test_root(&format!("wp1114-{tag}-{judge}-{standard}"));
    let out = root.join("rounds");
    let to = ["--from", "legacy", "--to", "neu", "--rounds-dir", out.to_str().unwrap()];
    let options = [options, &to].concat();
    let (code, said, summary) =
        run_to_end(&root, limit, main, "", files, (&options, standard), |_| {});
    let end = (code, get_str(&summary, "stop_reason"), judgments(&summary));
    assert_eq!(end, (1, Some("conflicts"), 1), "{tag}: {said}");
    assert!(!root.join("final.patch").exists(), "{tag}: {said}");
    let list = json::parse(file(&root, "conflicts.json").as_bytes()).unwrap();
    let of = |item| {
        let ([class, kind, label, _], (file, line, _)) = (what(item), at(item));
        ([class, kind, label], file, line)
    };
    let listed: Vec<_> = items(&list).iter().map(of).collect();
    assert_eq!(listed, want, "{tag}: {list:?}");
    same_value(standard, &root, &summary, 0);
}

/// Control: the destination has an entity of the same name. The new directive would find
/// it in place of the old one, so the image does not compile.
#[test]
fn wp1114_a_resident_of_the_same_name_is_refused() {
    let clash = ["collision/declaration", "sema_redefinition", "conflict"];
    let files = [("base.h", BASE)];
    refused("node", "struct Node { int v = 9; };", MAIN, &files, &[(clash, "base.h", 3)]);
}

/// Control: with the new directive, a resident would take a call (the program would give
/// another value), next to what the using-declaration names or through the directive alone.
/// The digest refuses both.
#[test]
fn wp1114_a_resident_that_would_take_a_call_is_refused() {
    let different = ["proof", "digest_different", "gap"];
    let pick = "#pragma once
#include \"dep/dep.h\"
namespace acme { inline int pick(long) { return 2; } }
";
    let base = "#pragma once
#include \"dep/pick.h\"
namespace legacy { using acme::Ref; using acme::pick; struct Node { int v = 2; }; }
";
    let main = MAIN.replace("cast(&n)->v - 3", "n.v + pick(1) - 5");
    let files = [("dep/pick.h", pick), ("base.h", base)];
    let res = "inline int pick(int) { return 7; }";
    refused("pick", res, &main, &files, &[(different, "m.cpp", 4)]);
    let main = MAIN.replace("cast(&n)->v", "n.v + half(1L)");
    let main = main.replace("using", "int half(double) { return 0; }\nusing");
    let res = "inline int half(long) { return 7; }";
    refused("half", res, &main, &[("base.h", BASE)], &[(different, "m.cpp", 5)]);
}

/// Control: an owned function with internal linkage, which the plan keeps in a list of its
/// own. It moves, and the front end's list has it. The directive goes.
#[test]
fn wp1114_a_listed_function_with_internal_linkage_keeps_no_directive() {
    let base = BASE.replace("struct Node", "static int s() { return 0; } struct Node");
    let main = MAIN.replace("- 3;", "- 3 + s();");
    published("static", &main, &[("base.h", &base)], "", &["using namespace neu;"]);
}

/// Control: of the namespace `legacy::sub`, which the front end's list has, only what a
/// namespace below it declares stays, and no sample has that.
#[test]
fn wp1114_a_listed_namespace_with_a_stayer_below_it_keeps_the_directive() {
    let deep = "#pragma once
namespace legacy { namespace sub { namespace deep { inline int d() { return 0; } } } }
";
    let names = NAMES.replace("legacy {", "legacy { namespace p {").replace("\n}\n", "\n} }\n");
    let base = format!(
        "#pragma once
#include \"dep/dep.h\"
{names}#include \"dep/deep.h\"
namespace legacy {{ using acme::Ref; namespace sub {{ struct Node {{ int v = 2; }}; }} }}
"
    );
    let main = MAIN.replace("cast(&n)->v", "n.v").replace("Node n", "sub::Node n");
    let files = [("dep/deep.h", deep), ("base.h", &base)];
    let line = "int main() { ::neu::Ref r{1}; ::neu::sub::Node n; return r.n + n.v - 3; }";
    published("listed-below", &main, &files, "", &[line]);
}

/// A directive in a block is decided as before this unit. In `old`, the old namespace stays
/// open in the image, and no record of the directive shows it: the first image has the
/// directive as written, with the names that move written out.
fn kept_in_a_block(tag: &str, before: &str, old: &str) {
    let base = format!(
        "#pragma once
#include \"dep/dep.h\"
{before}#include \"dep/old.h\"
namespace legacy {{ using acme::Ref; struct Node {{ int v = 2; }}; }}
"
    );
    let main = "#include \"res.h\"
#include \"base.h\"
int main() { using namespace legacy; Ref r{1}; Node n; return r.n + n.v - 3; }
";
    let line = "int main() { using namespace legacy; ::neu::Ref r{1}; ::neu::Node n; return r.n + n.v - 3; }";
    let old = format!("#pragma once\n{old}\n");
    let files = [DEP, RES, ("dep/old.h", &old), ("base.h", &base)];
    for (judge, options) in JUDGES {
        let options = [options, &["--from", "legacy", "--to", "neu"]].concat();
        for standard in STANDARDS {
            let tag = format!("wp1114-block-{tag}-{judge}-{standard}");
            let flag = format!("-std={standard}");
            let run = migrate_limited("8", &[&flag], &tag, main, &files, "", &options);
            let end = (run.stop(), judgments(&run.summary));
            assert_eq!(end, ("refusal_free", 1), "{tag}: {:?}", run.summary);
            assert_eq!(written(&run, "m.cpp"), [line], "{tag}: {}", run.patch);
            same_value(standard, &run.root, &run.summary, 0);
        }
    }
}

/// A read-only header opens the old namespace and declares nothing in it that has a row in
/// the facts. With the new name in the block, the default judge refused the changed body and
/// did not try the directive as written.
#[test]
fn wp1114_a_block_directive_beside_an_empty_read_only_opening() {
    for (tag, old) in [
        ("empty", "namespace legacy {}"),
        ("assert", "namespace legacy { static_assert(true); }"),
        ("alias", "namespace other {} namespace legacy { namespace alias = ::other; }"),
        ("using", "namespace other {} namespace legacy { using namespace other; }"),
        ("enum", "enum class Kind { One }; namespace legacy { using enum Kind; }"),
    ] {
        kept_in_a_block(tag, "", old);
    }
}

/// The same, where a read-only stayer comes after ten names.
#[test]
fn wp1114_a_block_directive_beside_a_stayer_that_no_sample_has() {
    kept_in_a_block("cut", NAMES, "namespace legacy { inline int old() { return 0; } }");
}

/// A limit that is stated in section 2 of the specification. The old namespace has a
/// read-only using-directive, and the literal operator that is found through it cannot be
/// written out. The image with the new directive does not parse, and the directive as written
/// is not tried.
#[test]
fn wp1114_a_literal_operator_through_a_read_only_directive_ends_with_an_item() {
    let old = "#pragma once
namespace other { inline int operator\"\"_q(unsigned long long) { return 1; } }
namespace legacy { using namespace other; }
";
    let base = "#pragma once
#include \"dep/old.h\"
namespace legacy { struct Node { int v = 2; }; }
";
    let main = "#include \"res.h\"
#include \"base.h\"
using namespace legacy;
int main() { Node n; return n.v + 1_q - 3; }
";
    let files = [RES, ("dep/old.h", old), ("base.h", base)];
    let item = ["spelling", "sema_udl_no_operator_raw", "gap"];
    for judge in JUDGES {
        for standard in STANDARDS {
            refused_by(judge, "8", "literal", standard, main, &files, &[(item, "m.cpp", 4)]);
        }
    }
}
