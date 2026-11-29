//! WP-208 review probes (untracked, `zz_`): order and warmth independence
//! of `walk/depth` through the public API.

mod common;

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

use slip_digest::query::{Keys, NoKey};
use slip_digest::{Cause, Detail, Input, Options, ReadOnly};
use slip_kiln::kiln::ast::DeclId;
use slip_model::Digest;
use slip_model::keys::RuleTable;

type Units = BTreeMap<String, Vec<(Digest, Digest, Option<Cause>)>>;

#[derive(Debug, PartialEq, Eq)]
struct Snap {
    units: Units,
    /// Cold `query::Keys` result per entity, as a sorted multiset.
    cold: Vec<String>,
    problems: Vec<String>,
}

fn fmt_res(r: &Result<Digest, NoKey>) -> String {
    match r {
        Ok(d) => format!("ok {:02x}{:02x}{:02x}{:02x}", d.0[0], d.0[1], d.0[2], d.0[3]),
        Err(e) => format!("{e:?}"),
    }
}

fn shuffle<T: Clone>(v: &[T], seed: u64) -> Vec<T> {
    let mut out = v.to_vec();
    let mut s = seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1;
    for i in (1..out.len()).rev() {
        s = s.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        let j = usize::try_from(s >> 33).unwrap() % (i + 1);
        out.swap(i, j);
    }
    out
}

/// Parses `files` (main `main.cpp`), digests, and checks cold, ascending,
/// descending and two shuffled warm `query::Keys` orders agree per entity.
fn snap(files: &[(&str, String)], rules: &RuleTable, existing_names: &[&str]) -> Snap {
    let files: Vec<(String, String)> =
        files.iter().map(|(a, b)| ((*a).to_owned(), b.clone())).collect();
    let rules = rules.clone();
    let existing_names: Vec<String> = existing_names.iter().map(|s| (*s).to_owned()).collect();
    common::on_walk_stack(move || {
        let refs: Vec<(&str, &str)> = files.iter().map(|(k, v)| (k.as_str(), v.as_str())).collect();
        let snippet = slip_kiln::snippet::Snippet {
            files: &refs,
            main: "main.cpp",
            include: &[""],
            std: "c++20",
        };
        slip_kiln::snippet::parse_with_tables(&snippet, &slip_kiln::snippet::Extra::default(), |p| {
            assert_eq!(p.errors, 0, "parse errors: {}", p.diagnostics);
            let path = |f| p.path(f).map(|s: &str| s.as_bytes().to_vec()).unwrap_or_default();
            let input = Input { ast: p.ast, sm: p.sm, subject_path: &path };
            // `existing`: keys of the named entities under no rule.
            let mut existing: Vec<Digest> = Vec::new();
            if !existing_names.is_empty() {
                let plain = Options {
                    rules: &RuleTable::empty(),
                    read_only: ReadOnly::EVERY_FILE,
                    existing: &[],
                    existing_local: &[],
                    detail: Detail::All,
                    names: true,
                    rule_use: false,
                    owned_lists: false,
                };
                let out = slip_digest::digest(&input, &plain);
                for n in &existing_names {
                    let k = out
                        .names
                        .iter()
                        .find(|(_, s)| s.starts_with(n.as_str()))
                        .unwrap_or_else(|| panic!("no unit {n}"))
                        .0;
                    existing.push(k);
                }
                existing.sort();
                existing.dedup();
            }
            let opts = Options {
                rules: &rules,
                read_only: ReadOnly::NO_FILE,
                existing: &existing,
                existing_local: &[],
                detail: Detail::All,
                names: true,
                rule_use: !rules.is_empty(),
                owned_lists: false,
            };
            let out = slip_digest::digest(&input, &opts);
            let causes: BTreeMap<Digest, Cause> = out.causes.iter().copied().collect();
            let mut units: Units = BTreeMap::new();
            for g in &out.digests.groups {
                for u in g.units.iter().flatten() {
                    let name = out
                        .names
                        .iter()
                        .find(|(k, _)| *k == u.key)
                        .map_or_else(|| "?".to_owned(), |(_, n)| n.clone());
                    if name.starts_with("<order>") {
                        continue;
                    }
                    units.entry(name).or_default().push((u.key, u.digest, causes.get(&u.key).copied()));
                }
            }
            for v in units.values_mut() {
                v.sort_by(|a, b| format!("{a:?}").cmp(&format!("{b:?}")));
            }
            // Entities.
            let k0 = Keys::with_rules(&input, &rules, ReadOnly::NO_FILE, &existing, &[]);
            let mut ents: Vec<DeclId> = p.ast.decls.ids().map(|d| k0.entity(d)).collect();
            ents.sort_by_key(|d| d.index());
            ents.dedup();
            let mut cold: BTreeMap<DeclId, Result<Digest, NoKey>> = BTreeMap::new();
            for &e in &ents {
                let mut k = Keys::with_rules(&input, &rules, ReadOnly::NO_FILE, &existing, &[]);
                cold.insert(e, k.key_id(e));
            }
            let mut problems = Vec::new();
            let mut orders: Vec<(String, Vec<DeclId>)> = vec![
                ("asc".into(), ents.clone()),
                ("desc".into(), ents.iter().rev().copied().collect()),
            ];
            for seed in [7u64, 4242] {
                orders.push((format!("shuf{seed}"), shuffle(&ents, seed)));
            }
            for (label, order) in &orders {
                let mut k = Keys::with_rules(&input, &rules, ReadOnly::NO_FILE, &existing, &[]);
                for &e in order {
                    let r = k.key_id(e);
                    if r != cold[&e] {
                        problems.push(format!(
                            "{label}: {e:?} warm {} vs cold {}",
                            fmt_res(&r),
                            fmt_res(&cold[&e])
                        ));
                    }
                }
            }
            // Digest against cold keys: a determinate declared unit's key
            // must be some entity's cold key.
            let cold_ok: BTreeSet<Digest> = cold.values().filter_map(|r| r.ok()).collect();
            for (name, v) in &units {
                for (key, _, cause) in v {
                    if cause.is_none() && !cold_ok.contains(key) && !name.contains('<') && !name.contains("(the ") {
                        problems.push(format!("digest determinate {name} has no cold Keys entity"));
                    }
                }
            }
            let mut cold_v: Vec<String> = cold.values().map(fmt_res).collect();
            cold_v.sort();
            Snap { units, cold: cold_v, problems }
        })
        .expect("parses")
    })
}

/// Runs `blocks` in four orders (as given, reversed, two shuffles) after
/// `prefix`, each block in its own header, and compares.
fn orders(name: &str, prefix: &str, blocks: &[String], rules: &RuleTable, existing: &[&str]) -> Snap {
    let idx: Vec<usize> = (0..blocks.len()).collect();
    let perms: Vec<Vec<usize>> =
        vec![idx.clone(), idx.iter().rev().copied().collect(), shuffle(&idx, 3), shuffle(&idx, 11)];
    let mut first: Option<Snap> = None;
    let mut failures = Vec::new();
    for (pi, perm) in perms.iter().enumerate() {
        let mut files: Vec<(&str, String)> = vec![("prefix.h", prefix.to_owned())];
        let names: Vec<String> = (0..blocks.len()).map(|i| format!("b{i}.h")).collect();
        for (i, b) in blocks.iter().enumerate() {
            files.push((Box::leak(names[i].clone().into_boxed_str()), b.clone()));
        }
        let mut main = String::from("#include \"prefix.h\"\n");
        for &i in perm {
            writeln!(main, "#include \"b{i}.h\"").unwrap();
        }
        files.push(("main.cpp", main));
        let s = snap(&files, rules, existing);
        for p in &s.problems {
            failures.push(format!("{name} order {pi}: {p}"));
        }
        if let Some(f) = &first {
            if f.units != s.units {
                for (k, v) in &f.units {
                    if s.units.get(k) != Some(v) {
                        failures.push(format!(
                            "{name} order {pi}: unit {k} differs: {v:?} vs {:?}",
                            s.units.get(k)
                        ));
                    }
                }
                for k in s.units.keys() {
                    if !f.units.contains_key(k) {
                        failures.push(format!("{name} order {pi}: unit {k} only here"));
                    }
                }
            }
            if f.cold != s.cold {
                failures.push(format!("{name} order {pi}: cold keys multiset differs"));
            }
        } else {
            first = Some(s);
        }
    }
    let first = first.unwrap();
    let deep = first
        .units
        .iter()
        .filter(|(_, v)| v.iter().any(|(_, _, c)| *c == Some(Cause::Unaccounted("walk/depth"))))
        .count();
    eprintln!("{name}: {} units, {deep} walk/depth", first.units.len());
    assert!(failures.is_empty(), "{}", failures.join("\n"));
    first
}

fn depth_names(s: &Snap) -> Vec<String> {
    s.units
        .iter()
        .filter(|(_, v)| v.iter().any(|(_, _, c)| *c == Some(Cause::Unaccounted("walk/depth"))))
        .map(|(k, _)| k.clone())
        .collect()
}

fn d150() -> (String, String) {
    let mut defs = String::from("template <class T> struct W {};\n");
    for i in 1..=150 {
        writeln!(defs, "struct D{i} {{").unwrap();
    }
    defs.push_str("static const int v = 1;\n");
    for _ in 1..=150 {
        defs.push_str("};\n");
    }
    let mut d = String::from("D1");
    for i in 2..=150 {
        write!(d, "::D{i}").unwrap();
    }
    (defs, d)
}

fn wrap(inner: &str, n: usize) -> String {
    let mut s = inner.to_owned();
    for _ in 0..n {
        s = format!("W<{s}>");
    }
    s
}

#[test]
fn zz_typedef_and_alias_template_chains() {
    let (mut defs, d) = d150();
    // typedef chain T0 = D150, Tk = W<T(k-1)>; alias template chain.
    writeln!(defs, "typedef {d} T0;").unwrap();
    for k in 1..=18 {
        writeln!(defs, "typedef W<T{}> T{k};", k - 1).unwrap();
    }
    defs.push_str("template <class T> using A1 = W<T>;\ntemplate <class T> using A2 = A1<A1<T>>;\n");
    let mut blocks = Vec::new();
    for k in 13..=18 {
        blocks.push(format!("void f{k}(T{k});\nT{k}* g{k}();\n"));
        blocks.push(format!("T{k} var{k};\n"));
    }
    blocks.push("void h15(A2<A2<A2<A2<A2<A2<A2<T1>>>>>>>);\n".to_owned());
    blocks.push("void h16(A2<A2<A2<A2<A2<A2<A2<T2>>>>>>>);\n".to_owned());
    blocks.push("using U17 = A1<T16>; void u17(U17); U17 uv17;\n".to_owned());
    let s = orders("typedef", &defs, &blocks, &RuleTable::empty(), &[]);
    eprintln!("typedef deep: {:?}", depth_names(&s));
}

#[test]
fn zz_decltype_deep_expressions() {
    let (mut defs, d) = d150();
    writeln!(defs, "using DT = {d};").unwrap();
    let mut blocks = Vec::new();
    for k in 14..=18 {
        let w = wrap("DT", k);
        blocks.push(format!(
            "template <class T> auto dt{k}(T t) -> decltype(t + {d}::v + sizeof({w}));\n"
        ));
        blocks.push(format!("auto dv{k}() -> decltype({w}{{}});\n"));
        blocks.push(format!("decltype({w}{{}}) dw{k};\n"));
    }
    let s = orders("decltype", &defs, &blocks, &RuleTable::empty(), &[]);
    eprintln!("decltype deep: {:?}", depth_names(&s));
}

#[test]
fn zz_base_chains_and_default_args() {
    let (mut defs, d) = d150();
    writeln!(defs, "using DT = {d};").unwrap();
    defs.push_str("template <class B> struct Der : B {};\nstruct Base0 {};\n");
    let mut blocks = Vec::new();
    for k in [14usize, 15, 16, 17] {
        let w = wrap("DT", k);
        writeln!(defs, "template <class T = {w}> struct X{k} {{}};").unwrap();
        blocks.push(format!("void fx{k}(X{k}<>);\n"));
        blocks.push(format!("X{k}<> xv{k};\n"));
        let mut der = "Base0".to_owned();
        for _ in 0..(k * 4) {
            der = format!("Der<{der}>");
        }
        blocks.push(format!("struct S{k} : {der} {{}};\nvoid fs{k}({der});\n"));
    }
    // A deep plain-class base chain.
    let mut chain = String::from("struct B0 {};\n");
    for i in 1..=260 {
        writeln!(chain, "struct B{i} : B{} {{ int m{i}; }};", i - 1).unwrap();
    }
    blocks.push(chain);
    let s = orders("bases", &defs, &blocks, &RuleTable::empty(), &[]);
    eprintln!("bases deep: {:?}", depth_names(&s));
}

#[test]
fn zz_friend_first_then_direct() {
    let (mut defs, d) = d150();
    writeln!(defs, "using DT = {d};").unwrap();
    let mut blocks = Vec::new();
    for k in [15usize, 16, 17] {
        let w = wrap("DT", k);
        blocks.push(format!("struct F{k} {{ friend void ff{k}({w}); }};\n"));
        blocks.push(format!("void ff{k}({w});\nvoid gg{k}({w}*);\n"));
        blocks.push(format!(
            "template <class T> struct TF{k} {{ friend void tf{k}(TF{k}, {w}) {{}} }};\n\
             inline void use{k}() {{ tf{k}(TF{k}<int>{{}}, {w}{{}}); }}\n"
        ));
    }
    let s = orders("friend", &defs, &blocks, &RuleTable::empty(), &[]);
    eprintln!("friend deep: {:?}", depth_names(&s));
}

fn ns_rule(from: &str, to: &str) -> slip_model::keys::Rule {
    use slip_model::keys::{KeyKind, Name, Parent, Rule};
    Rule {
        kind: KeyKind::Namespace,
        parent: Parent::Root,
        name: Name::Identifier(to.as_bytes().to_vec()),
        disc: None,
        to_parent: Parent::Root,
        to_name: Name::Identifier(from.as_bytes().to_vec()),
    }
}

#[test]
fn zz_views_and_existing_probes() {
    // `acme` mapped to `legacy`, with an existing member so `acme` has two
    // views; nested namespaces near the limit, members in both views.
    let rules = RuleTable::new(vec![ns_rule("legacy", "acme")]).unwrap();
    let (mut defs, d) = d150();
    writeln!(defs, "using DT = {d};").unwrap();
    defs.push_str("namespace acme { int keep(); }\n");
    let mut blocks = Vec::new();
    let mut open = String::new();
    let mut close = String::new();
    for i in 1..=196 {
        write!(open, "namespace q{i} {{ ").unwrap();
        close.push_str("} ");
    }
    for (j, extra) in [(0usize, ""), (1, "namespace q197 { "), (2, "namespace q197 { namespace q198 { ")]
        .iter()
    {
        let closes = "} ".repeat(*j);
        blocks.push(format!("namespace acme {{ {open}{extra} int m{j}(); {closes}{close} }}\n"));
    }
    for k in [14usize, 15, 16] {
        let w = wrap("DT", k);
        blocks.push(format!("namespace acme {{ void p{k}({w}); inline void ip{k}({w}) {{}} }}\n"));
        blocks.push(format!("namespace acme {{ {w} pv{k}; }}\n"));
        blocks.push(format!("void outside{k}({w});\n"));
    }
    blocks.push("namespace other { int y(); }\n".to_owned());
    let s = orders("views", &defs, &blocks, &rules, &["acme::keep()", "acme::p15("]);
    eprintln!("views deep: {:?}", depth_names(&s));
}
