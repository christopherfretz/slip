//! zz_ probe (PR 2c FR1 re-check): digest bytes of a few sources under rules
//! with and without `existing` lists, printed as hashes of the whole
//! `Output` so two commits can be compared. Untracked; deleted at the end.
use slip_digest::{Detail, Input, Options};
use slip_model::Digest;
use slip_model::keys::{KeyKind, Name, Parent, Rule, RuleTable};
use std::hash::{Hash, Hasher};

fn ns_rule(from: &str, to: &str) -> Rule {
    Rule {
        kind: KeyKind::Namespace,
        parent: Parent::Root,
        name: Name::Identifier(to.as_bytes().to_vec()),
        disc: None,
        to_parent: Parent::Root,
        to_name: Name::Identifier(from.as_bytes().to_vec()),
    }
}

fn deep(inner: &str, n: usize) -> String {
    let mut s = String::from("namespace acme {\n");
    for _ in 0..n {
        s.push_str("namespace {\n");
    }
    s.push_str(inner);
    for _ in 0..n {
        s.push_str("}\n");
    }
    s.push_str("}\n");
    s
}

fn sources() -> Vec<(String, String)> {
    let mut v = Vec::new();
    v.push((
        "adl".into(),
        "namespace legacy { struct S {}; int f(S) { return 1; } template <class T> int g(T t) { return f(t); } }\n\
         namespace acme { inline namespace v1 { struct T {}; int f(T) { return 2; } } static union { int au; int bu; }; }\n\
         namespace other { using namespace acme; int u() { return f(T{}) + au; } }\n\
         int top() { return acme::f(acme::T{}) + legacy::g(legacy::S{}); }\n"
            .to_owned(),
    ));
    v.push((
        "cycle".into(),
        "namespace other { int y() { return 1; } }\n\
         namespace acme { template <class T> void f(T) requires requires { [] {}; }; int g() { return 2; } }\n"
            .to_owned(),
    ));
    v.push((
        "deep".into(),
        format!(
            "{}namespace acme {{ template <class T> auto c(T t) -> decltype(t); }}\nnamespace other {{ int y(); }}\n",
            deep("namespace t1 { int x1(); }\nint m();\n", 210)
        ),
    ));
    v.push((
        "enum".into(),
        "namespace acme { enum class E { A, B }; enum U { U1 }; using Al = int; int v = 3; extern \"C\" int cf(); struct C { int m; union { int cu; }; }; }\n\
         int glob() { return acme::v + acme::U1 + static_cast<int>(acme::E::A); }\n"
            .to_owned(),
    ));
    v
}

fn hash_of<T: std::fmt::Debug>(t: &T) -> u64 {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    format!("{t:?}").hash(&mut h);
    h.finish()
}

#[test]
fn zz_bytes() {
    let tables: Vec<(&str, RuleTable)> = vec![
        ("none", RuleTable::empty()),
        ("acme", RuleTable::new(vec![ns_rule("legacy", "acme")]).unwrap()),
        ("legacy", RuleTable::new(vec![ns_rule("acme", "legacy"), ns_rule("x_old", "other")]).unwrap()),
    ];
    let handle = std::thread::Builder::new()
        .stack_size(slip_digest::STACK_SIZE)
        .spawn(move || {
            for (tag, src) in sources() {
                let files = [("main.cpp", src.as_str())];
                let snippet = slip_kiln::snippet::Snippet { files: &files, main: "main.cpp", include: &[""], std: "c++20" };
                slip_kiln::snippet::parse_with_tables(&snippet, &slip_kiln::snippet::Extra::default(), |p| {
                    assert_eq!(p.errors, 0, "{tag}");
                    let path = |f| p.path(f).map(|s: &str| format!("/case/{s}").into_bytes()).unwrap_or_default();
                    let input = Input { ast: p.ast, sm: p.sm, subject_path: &path };
                    // A list, for the "with a list" lines: every namespace-member record of the unmapped walk.
                    let recs = slip_digest::records::records(&input, &RuleTable::empty(), slip_digest::ReadOnly::EVERY_FILE, &[], &[]).unwrap();
                    for (rt, rules) in &tables {
                        for (lt, existing) in [("nolist", Vec::<Digest>::new()), ("list", {
                            let mut e: Vec<Digest> = recs.iter().filter(|r| r.name.starts_with("other") || r.name == "acme::g()" || r.name == "acme::t1" ).map(|r| r.id).collect();
                            e.sort(); e.dedup(); e
                        })] {
                            if rules.is_empty() && lt == "list" { continue; }
                            let out = slip_digest::digest(&input, &Options {
                                rules,
                                read_only: slip_digest::ReadOnly::EVERY_FILE,
                                existing: &existing,
                                existing_local: &[],
                                detail: Detail::All,
                                names: true,
                                rule_use: !rules.is_empty(),
                            });
                            let ind = out.digests.groups.iter().map(|g| format!("{g:?}").matches("indeterminate").count()).sum::<usize>();
                            println!("ZZBYTES {tag}/{rt}/{lt}: tu={:02x?} out={:016x} groups={} ind~{} causes={:?}", &out.digests.tu.0[..6], hash_of(&out), out.digests.groups.len(), ind, out.causes);
                        }
                    }
                })
                .expect("parses");
            }
        })
        .unwrap();
    handle.join().unwrap();
}
