//! Review probe (WP-505 pin move): the Kiln change at this pin (WP-5470)
//! adds declarator-chunk entries to a templated variable's `DeclType`
//! region and lifts nested-prototype parameters to their owner. Slip reads
//! `subst_region` in the digest (`subst/attempt.rs`). This probe digests
//! the shapes of that change, each in a namespace written in two blocks,
//! and prints what Slip sees: parse errors, substitution keys, region
//! parts, indeterminate causes, and the verdict for an identical image and
//! for a relocated one (namespace `m` -> `n`). Run it at the pin and at the
//! previous pin and compare the printed lines.

use slip_digest::{Cause, Detail, Input, Options, Output, ReadOnly, digest};
use slip_kiln::snippet::{Extra, Snippet, parse_with_tables};
use slip_model::Digest;
use slip_model::keys::{KeyKind, Name, Parent, Rule, RuleTable};
use slip_model::verdict::VerdictKind;
use slip_verify::compare::{Exemptions, compare_groups, verdict};

const STD: &str = "namespace std { template <class T> T &&declval() noexcept; }\n";

/// `(name, source)`: `NS` is the namespace of the type the patterns bind.
const SHAPES: &[(&str, &str)] = &[
    (
        "sdm_nested_fn_param",
        "struct Base { using X = int; static const int N = 2; int m; };\n\
         namespace NS { struct S : Base {}; }\n\
         namespace lib { struct early {}; }\n\
         namespace lib {\n\
         template <class T> struct H { static void (*fp)(void (*)(typename T::X)); };\n\
         template <class T> void (*H<T>::fp)(void (*)(typename T::X)) = nullptr;\n\
         }\n\
         auto u = lib::H<NS::S>::fp;\n",
    ),
    (
        "var_template_array_bound",
        "struct Base { using X = int; static const int N = 2; int m; };\n\
         namespace NS { struct S : Base {}; }\n\
         namespace lib { struct early {}; }\n\
         namespace lib { template <class T> int arr[T::N] = {}; }\n\
         int *u = lib::arr<NS::S>;\n",
    ),
    (
        "var_template_nested_fn_param",
        "struct Base { using X = int; static const int N = 2; int m; };\n\
         namespace NS { struct S : Base {}; }\n\
         namespace lib { struct early {}; }\n\
         namespace lib { template <class T> void (*vp)(void (*)(typename T::X)) = nullptr; }\n\
         auto u = lib::vp<NS::S>;\n",
    ),
    (
        "var_template_member_pointer",
        "struct Base { using X = int; static const int N = 2; int m; };\n\
         namespace NS { struct S : Base {}; }\n\
         namespace lib { struct early {}; }\n\
         namespace lib { template <class T> int T::*mp = nullptr; }\n\
         auto u = lib::mp<NS::S>;\n",
    ),
    (
        "default_targ_nested_prototype",
        "struct Base { using X = int; static const int N = 2; int m; };\n\
         namespace NS { struct S : Base {}; }\n\
         namespace lib { struct early {}; }\n\
         namespace lib {\n\
         template <class T, typename Pred = bool (*)(const decltype(*std::declval<T>()) &)>\n\
         bool any(T, Pred = nullptr) { return true; }\n\
         }\n\
         NS::S *p; bool u = lib::any(p);\n",
    ),
    (
        "param_type_nested_prototype",
        "struct Base { using X = int; static const int N = 2; int m; };\n\
         namespace NS { struct S : Base {}; }\n\
         namespace lib { struct early {}; }\n\
         namespace lib { template <class T> int g(void (*)(typename T::X)) { return 0; } }\n\
         int u = lib::g<NS::S>(nullptr);\n",
    ),
];

fn ident(s: &str) -> Name {
    Name::Identifier(s.as_bytes().to_vec())
}

fn moved() -> RuleTable {
    let rule = Rule {
        kind: KeyKind::Namespace,
        parent: Parent::Root,
        name: ident("m"),
        disc: None,
        to_parent: Parent::Root,
        to_name: ident("n"),
    };
    RuleTable::new(vec![rule]).expect("namespace rule")
}

struct Image {
    output: Output,
    lines: Vec<String>,
}

fn image(src: &str, rules: &RuleTable) -> Image {
    let files = [("main.cpp", src)];
    let snippet = Snippet { files: &files, main: "main.cpp", include: &[""], std: "c++20" };
    parse_with_tables(&snippet, &Extra::default(), |p| {
        let mut lines = vec![format!("errors {}", p.errors)];
        if p.errors != 0 {
            lines.push(format!("diagnostics {}", p.diagnostics.to_string().replace('\n', " | ")));
        }
        let ast = p.ast;
        let refs = &ast.written_refs;
        let mut keys = Vec::new();
        for (id, k) in refs.subst_keys() {
            let parts: Vec<String> = refs
                .subst_region(ast, id)
                .map(|(_, part, index)| format!("{part:?}#{index}"))
                .collect();
            keys.push(format!(
                "key {:?} {:?} rows {} region [{}]",
                k.kind,
                k.outcome,
                refs.subst_rows(id).len(),
                parts.join(",")
            ));
        }
        keys.sort();
        lines.extend(keys);
        let path = |f| p.sm.file_name(f).as_bytes().to_vec();
        let input = Input { ast, sm: p.sm, subject_path: &path, inclusions: Some(p.inclusions()) };
        let opts = Options {
            rules,
            read_only: ReadOnly::new(&|_| false),
            existing: &[],
            existing_local: &[],
            existing_openings: &[],
            detail: Detail::All,
            names: true,
            rule_use: false,
            reach_net: false,
            tokens: &[],
            owned_lists: false,
        };
        let output = digest(&input, &opts);
        Image { output, lines }
    })
    .expect("parsed and digested")
}

fn causes(i: &Image) -> Vec<(String, Cause)> {
    let mut causes: Vec<_> = i
        .output
        .causes
        .iter()
        .map(|(key, cause)| {
            let name = i.output.names.iter().find(|(k, _)| k == key).map_or("?", |n| n.1.as_str());
            (name.to_owned(), *cause)
        })
        .collect();
    causes.sort_unstable_by(|a, b| a.0.cmp(&b.0));
    causes
}

fn compare(pre: &Image, post: &Image) -> (VerdictKind, Vec<String>) {
    let a: Vec<_> = pre.output.digests.groups.iter().collect();
    let b: Vec<_> = post.output.digests.groups.iter().collect();
    let cmp = compare_groups(&a, &b, &Exemptions::default()).expect("groups comparable");
    let zero = Digest([0; 32]);
    let v = verdict(cmp, zero, zero, 64);
    let findings = v
        .findings
        .iter()
        .map(|f| {
            let name = pre
                .output
                .names
                .iter()
                .chain(&post.output.names)
                .find_map(|(k, n)| (Some(*k) == f.key).then_some(n.as_str()))
                .unwrap_or("?");
            format!("{:?} {name}", f.kind)
        })
        .collect();
    (v.kind, findings)
}

#[test]
fn zz_wp505_nested_declarator_shapes() {
    let mut out = Vec::new();
    for (name, body) in SHAPES {
        let pre = image(&format!("{STD}{}", body.replace("NS", "n")), &RuleTable::empty());
        let post = image(&format!("\n\n{STD}{}", body.replace("NS", "m")), &moved());
        out.push(format!("== {name}"));
        out.extend(pre.lines.iter().map(|l| format!("pre {l}")));
        out.extend(post.lines.iter().map(|l| format!("post {l}")));
        for (unit, cause) in causes(&pre) {
            out.push(format!("pre cause {unit}: {cause:?}"));
        }
        for (unit, cause) in causes(&post) {
            out.push(format!("post cause {unit}: {cause:?}"));
        }
        out.push(format!("units {}", pre.output.names.len()));
        let same = compare(&pre, &pre);
        out.push(format!("verdict pre/pre {:?} {:?}", same.0, same.1));
        let rel = compare(&pre, &post);
        out.push(format!("verdict pre/relocated {:?} {:?}", rel.0, rel.1));
        assert!(pre.lines[0] == "errors 0" && post.lines[0] == "errors 0", "{name}: {:?}", pre.lines);
    }
    let text = out.join("\n");
    println!("{text}");
    if let Ok(path) = std::env::var("ZZ_WP505_OUT") {
        std::fs::write(path, format!("{text}\n")).expect("write probe output");
    }
}
