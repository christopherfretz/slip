//! review-230 probes. Copied helpers from api_keys: `slip_digest::query::Keys` (`docs/wp/WP-087.md`): the keys a
//! transform's declarations need (`spec/api.md` §7.5 rules 1 to 3,
//! `spec/verify.md` §2.1, §2.3, §9.5, `spec/edits.md` §9.1, §9.2, §9.7).
//!
//! Tests 1, 6 and 8 run over every directory of the pair tests, both
//! sides: what `Keys` gives must be what the full walk gives, for every
//! unit. The others are snippets.

#![allow(dead_code, unused_imports)]
mod common;

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use common::Side;
use slip_digest::query::{Keys, NoKey, WalkUnit, walk_units};
use slip_digest::{Cause, Detail, Input, Options, Output, ReadOnly};
use slip_kiln::kiln::ast::Ast;
use slip_kiln::kiln::ast::decl::DeclKind;
use slip_kiln::kiln::ast::ids::DeclId;
use slip_kiln::kiln::ast::names::DeclNameView;
use slip_kiln::kiln::ast::templates::SpecKind;
use slip_model::Digest;
use slip_model::digests::GroupClass;
use slip_model::keys::{Key, KeyKind, Name, Parent, Rule, RuleTable};

/// Parses `files` (the first the main file) and gives `f` the input on
/// the walk's stack; `Err` when it does not parse, and the error count.
fn with_input<R: Send>(
    files: &[(&str, &str)],
    std: &str,
    args: &[&str],
    defines: &[&str],
    target: Option<&str>,
    f: impl FnOnce(&Input<'_>) -> R + Send,
) -> Result<(R, u32), String> {
    let snippet = slip_kiln::snippet::Snippet { files, main: files[0].0, include: &[""], std };
    let extra = slip_kiln::snippet::Extra { args, target, defines, undefines: &[] };
    slip_kiln::snippet::parse_with_tables(&snippet, &extra, |p| {
        let paths: Vec<Vec<u8>> =
            p.sm.file_ids()
                .map(|f| p.path(f).map(|s: &str| s.as_bytes().to_vec()).unwrap_or_default())
                .collect();
        let (ast, sm) = (p.ast, p.sm);
        let r = common::on_walk_stack(|| {
            let path = |f: slip_kiln::kiln::source::FileId| {
                paths.get(f.index()).cloned().unwrap_or_default()
            };
            let input = Input { ast, sm, subject_path: &path, inclusions: None };
            f(&input)
        });
        (r, p.errors)
    })
}

/// [`with_input`] over one C++20 file `main.cpp` that must parse without
/// an error.
fn snippet<R: Send>(source: &str, f: impl FnOnce(&Input<'_>) -> R + Send) -> R {
    let (r, errors) = with_input(&[("main.cpp", source)], "c++20", &[], &[], None, f)
        .unwrap_or_else(|e| panic!("does not parse: {e}\n{source}"));
    assert_eq!(errors, 0, "{source}");
    r
}

fn digest(input: &Input<'_>, rules: &RuleTable) -> Output {
    slip_digest::digest(
        input,
        &Options {
            rules,
            read_only: ReadOnly::NO_FILE,
            existing: &[],
            existing_local: &[],
            existing_openings: &[],
            detail: Detail::All,
            names: true,
            rule_use: false,
            reach_net: false,
            owned_lists: false,
        },
    )
}

/// The identifier `d` is declared with, if it has one.
fn ident(ast: &Ast, d: DeclId) -> Option<&str> {
    match ast.names.view(ast.decls.get(d).name()) {
        DeclNameView::Identifier(s) => Some(ast.symbols().as_str(s)),
        _ => None,
    }
}

/// Every declaration named `name` of kind `kind`, in arena order.
fn decls(ast: &Ast, name: &str, kind: DeclKind) -> Vec<DeclId> {
    ast.decls
        .ids()
        .filter(|&d| ast.decls.get(d).kind() == kind && ident(ast, d) == Some(name))
        .collect()
}

/// Whether `d` was made by instantiation (a member of a specialisation,
/// or a specialisation), not written.
fn instantiated(ast: &Ast, d: DeclId) -> bool {
    ast.member_spec_info(d).is_some()
        || ast.spec_info(d).is_some_and(|(_, s)| s.kind == SpecKind::ImplicitInstantiation)
}

/// The written entities named `name` of kind `kind` (their first
/// declarations), in arena order.
fn written(ast: &Ast, name: &str, kind: DeclKind) -> Vec<DeclId> {
    let mut all: Vec<DeclId> = decls(ast, name, kind)
        .into_iter()
        .filter(|&d| !instantiated(ast, d))
        .map(|d| ast.first(d))
        .collect();
    all.sort();
    all.dedup();
    all
}

/// The one written entity named `name` of kind `kind` (its first
/// declaration).
fn one(ast: &Ast, name: &str, kind: DeclKind) -> DeclId {
    nth(ast, name, kind, 0, 1)
}

/// The `i`th of the `of` written entities named `name` of kind `kind`.
fn nth(ast: &Ast, name: &str, kind: DeclKind, i: usize, of: usize) -> DeclId {
    let all = written(ast, name, kind);
    assert_eq!(all.len(), of, "{name} ({kind:?}): {all:?}");
    all[i]
}

/// Every declaration of kind `kind`.
fn of_kind(ast: &Ast, kind: DeclKind) -> Vec<DeclId> {
    ast.decls.ids().filter(|&d| ast.decls.get(d).kind() == kind).collect()
}


#[allow(dead_code)]
fn dump(input: &Input<'_>) -> String {
    let ast = input.ast;
    let out = digest(input, &RuleTable::empty());
    let names: BTreeMap<Digest, String> = out.names.iter().cloned().collect();
    let mut s = String::new();
    for (k, c) in &out.causes {
        s.push_str(&format!("CAUSE {:?} {:?}\n", names.get(k), c));
    }
    let mut keys = Keys::new(input);
    let mut seen = BTreeSet::new();
    for d in ast.decls.ids() {
        let k = ast.decls.get(d).kind();
        if !matches!(k, DeclKind::Function | DeclKind::Var) {
            continue;
        }
        let Some(n) = ident(ast, d) else { continue };
        if !n.starts_with('p') && !n.starts_with('c') && n != "f" {
            continue;
        }
        let ll = ast.language_linkage(d);
        let key = keys.key(d).map(|k| format!("{:?} {:?}", k.parent, k.name)).unwrap_or_else(|e| format!("NOKEY {e:?}"));
        let id = keys.key_id(d).map(|k| format!("{:02x}{:02x}", k.0[0], k.0[1])).unwrap_or_default();
        if seen.insert((d, n.to_owned())) {
            s.push_str(&format!("{n} {d:?} first={:?} {ll:?} key={id} {key}\n", ast.first(d)));
        }
    }
    s
}

#[test]
fn zz_review230_probes() {
    let dir = std::path::Path::new("/Volumes/AgentWork/slip-helper/.build/review-230/probes");
    let mut all = String::new();
    for f in ["p1", "p2", "p3", "p4", "p5", "p6", "p7", "p9", "k1", "k2", "k3"] {
        let src = std::fs::read_to_string(dir.join(format!("{f}.cpp"))).unwrap();
        let r = with_input(&[("main.cpp", src.as_str())], "c++20", &[], &[], None, dump);
        match r {
            Ok((s, errs)) => all.push_str(&format!("== {f} errors={errs}\n{s}")),
            Err(e) => all.push_str(&format!("== {f} PARSE-ERR {e}\n")),
        }
    }
    let src = std::fs::read_to_string(dir.join("p8.c")).unwrap();
    for std in ["c11", "c17"] {
        let r = with_input(&[("main.c", src.as_str())], std, &[], &[], None, dump);
        match r {
            Ok((s, errs)) => all.push_str(&format!("== p8 {std} errors={errs}\n{s}")),
            Err(e) => all.push_str(&format!("== p8 {std} PARSE-ERR {e}\n")),
        }
    }
    std::fs::write(dir.join("out.txt"), &all).unwrap();
    println!("{all}");
}

#[test]
fn zz_review230_c_tu() {
    use slip_kiln::{ParseOptions, parse_observer_with};
    use slip_model::hash::content_digest;
    use slip_model::{Command, FileRef, Language, Observer, Phase};

    let dir = common::work_root().join(format!("zz-review230-c-tu-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("mkdir");
    let src = "int p8_fn(void) { return 1; }\nint p8_var = 2;\nconst int p8_const = 3;\nstatic int p8_static = 4;\nint p8_use(void) { extern int p8_blk; return p8_blk + p8_static; }\nint p8_blk = 5;\n";
    let main_path = dir.join("main.c");
    std::fs::write(&main_path, src).expect("write main.c");
    let real_dir = std::fs::canonicalize(&dir).expect("canon dir");
    let real_main = std::fs::canonicalize(&main_path).expect("canon main");
    let dir_bytes = real_dir.as_os_str().as_encoded_bytes().to_vec();
    let main_bytes = real_main.as_os_str().as_encoded_bytes().to_vec();
    let command = Command {
        directory: dir_bytes,
        argv: vec![b"clang".to_vec(), b"-std=c11".to_vec(), b"-c".to_vec(), main_bytes.clone()],
        env: Vec::new(),
    };
    let obs = Observer {
        id: command.observer_id(),
        command,
        language: Language::C,
        main: FileRef {
            path: main_bytes,
            size: src.len() as u64,
            content: content_digest(src.as_bytes()),
        },
        cost_hint: src.len() as u64,
        origins: Vec::new(),
    };
    let (_shard, errs) =
        parse_observer_with(&obs, Phase::Verify, 1, ParseOptions::default(), |u| {
            let ast = u.ast();
            let sm = u.sm();
            let paths: Vec<Vec<u8>> = sm
                .file_ids()
                .map(|f| u.real_path(f).map_or_else(Vec::new, <[u8]>::to_vec))
                .collect();
            common::on_walk_stack(|| {
                let subj = |f: slip_kiln::kiln::source::FileId| {
                    paths.get(f.index()).cloned().unwrap_or_default()
                };
                let input = Input { ast, sm, subject_path: &subj, inclusions: None };
                let mut k = Keys::new(&input);
                let mut errs = Vec::new();
                for (name, kind, want) in [
                    ("p8_fn", DeclKind::Function, Parent::CLinkage),
                    ("p8_var", DeclKind::Var, Parent::CLinkage),
                    ("p8_const", DeclKind::Var, Parent::CLinkage),
                    ("p8_static", DeclKind::Var, Parent::Root),
                    ("p8_blk", DeclKind::Var, Parent::CLinkage),
                ] {
                    for d in decls(ast, name, kind) {
                        let p = k.key(d).expect(name).parent;
                        let id = k.key_id(d).ok();
                        println!("{name} {d:?} first={:?} {p:?} {:?}", ast.first(d), id.map(|x| x.0[0]));
                        if p != want {
                            errs.push(format!("{name}: {p:?}, want {want:?}"));
                        }
                    }
                }
                errs
            })
        })
        .expect("parse_observer_with");
    let _ = std::fs::remove_dir_all(&dir);
    let errs = errs.expect("c tu parses");
    assert!(errs.is_empty(), "{errs:#?}");
}
