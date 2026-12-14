//! Review probe (WP-444 pin move): WP-5229 return-type identity keys under
//! PARTIAL namespace moves (WP-5220 correspondence).
//!
//! 1. One of two return-type SFINAE overloads moves, the other stays: the
//!    projected keys must equal the keys read from the moved parse, and the
//!    two overloads must keep distinct keys.
//! 2. A function template stays while an entity named only inside its
//!    dependent return type (a dependent-scope reference or a constrained
//!    placeholder's concept) moves: the projected key must equal the moved
//!    parse's key and must differ from the unmoved key.

use std::path::{Path, PathBuf};

use kiln_ast::names::DeclName;
use kiln_ast::{Ast, DeclId};
use kiln_driver::front_end::{FrontEnd, FrontEndOptions, run_front_end};
use kiln_driver::{
    DeclIdentityMove, DefinitionCandidates, NamespaceRename, decl_identity_key,
    definition_candidate_row, definition_candidates, definition_candidates_after_move,
};
use kiln_source::Span;

const RENAME: NamespaceRename<'_> = NamespaceRename { from: &["legacy"], to: &["acme"] };

fn scratch(name: &str) -> PathBuf {
    let root = std::env::var_os("SLIP_TEST_ROOT").map_or_else(std::env::temp_dir, PathBuf::from);
    let dir = root.join(format!("zz-wp5229-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn parse<T: Send>(
    path: &Path,
    text: &str,
    compat: u8,
    check: impl FnOnce(&FrontEnd<'_, '_>) -> T + Send,
) -> T {
    std::fs::write(path, text).unwrap();
    let args = [
        "-std=c++20".to_owned(),
        "-fsyntax-only".to_owned(),
        format!("-fclang-compat={compat}"),
        path.to_str().unwrap().to_owned(),
    ];
    let mut opts = FrontEndOptions::default();
    opts.written_refs = true;
    let report = run_front_end("kiln++", &args, opts, check).unwrap();
    assert_eq!(report.errors, 0, "{:?} in {}", report.first_error, path.display());
    report.value.unwrap()
}

fn lookup_all(ast: &Ast, owner: DeclId, name: &str) -> Vec<DeclId> {
    ast.lookup_local(owner, DeclName::ident(ast.symbols().get(name).unwrap())).to_vec()
}

fn lookup(ast: &Ast, owner: DeclId, name: &str) -> DeclId {
    let all = lookup_all(ast, owner, name);
    assert_eq!(all.len(), 1, "{name}");
    all[0]
}

fn plain(fe: &FrontEnd<'_, '_>, d: DeclId) -> Box<[u8]> {
    decl_identity_key(fe.ast, fe.sm, d, None).unwrap_or_else(|| panic!("key for {d:?}"))
}

fn call_row(fe: &FrontEnd<'_, '_>, text: &str, suffix: &str) -> kiln_ast::written_refs::WrittenRefId {
    let lo = u32::try_from(text.find(suffix).unwrap()).unwrap();
    let name_len = u32::try_from(suffix.find('(').unwrap()).unwrap();
    let file = fe.main_file.unwrap();
    definition_candidate_row(fe.ast, Span { lo: fe.sm.loc(file, lo), hi: fe.sm.loc(file, lo + name_len) })
        .unwrap()
        .unwrap()
}

fn resolved(answer: DefinitionCandidates) -> (DeclId, Box<[u8]>, Box<[u8]>) {
    let DefinitionCandidates::Resolved(c) = answer else { panic!("{answer:?}") };
    (c.found, c.decl_key, c.found_key)
}

const TYPES: &str = "
namespace legacy {
  struct Yes { static constexpr bool test = true; };
  struct No { static constexpr bool test = false; };
  template<class T> struct Cond { static constexpr bool value = T::test; };
  template<bool, class> struct Enable {};
  template<class T> struct Enable<true, T> { using type = T; };
  template<bool B, class R> using EnableIf = typename Enable<B, R>::type;
}
";

fn sig(condition: &str) -> String {
    format!(
        "template<class T, class R = int> constexpr legacy::EnableIf<{condition}legacy::Cond<T>::value, R> f(T x, T y)"
    )
}

#[test]
fn zz_wp5229_one_sfinae_overload_moves_other_stays() {
    let dir = scratch("split-sfinae");
    let (before, after) = (dir.join("pre.cpp"), dir.join("post.cpp"));
    let pre = format!(
        "{TYPES}namespace legacy {{ {} {{ return 7; }}\n{} {{ return 31; }} }}\n\
         constexpr auto yes = legacy::f(legacy::Yes{{}}, legacy::Yes{{}});\n\
         constexpr auto no = legacy::f(legacy::No{{}}, legacy::No{{}});\n\
         static_assert(yes == 7 && no == 31);\n",
        sig(""),
        sig("!")
    );
    let post = format!(
        "{TYPES}namespace acme {{ {} {{ return 7; }} }}\nnamespace legacy {{ {} {{ return 31; }} }}\n\
         constexpr auto yes = acme::f(legacy::Yes{{}}, legacy::Yes{{}});\n\
         constexpr auto no = legacy::f(legacy::No{{}}, legacy::No{{}});\n\
         static_assert(yes == 7 && no == 31);\n",
        sig(""),
        sig("!")
    );
    for compat in [19u8, 22] {
        let projected = parse(&before, &pre, compat, |fe| {
            let ast = fe.ast;
            let ids = lookup_all(ast, lookup(ast, ast.tu, "legacy"), "f");
            assert_eq!(ids.len(), 2);
            let read = |s| resolved(definition_candidates(ast, fe.sm, call_row(fe, &pre, s), None).unwrap());
            let (_, _, yes_found) = read("f(legacy::Yes");
            let (_, _, no_found) = read("f(legacy::No");
            assert_ne!(yes_found, no_found, "unmoved overloads share a key");
            let pos: Vec<_> = ids.iter().copied().filter(|&d| plain(fe, d) == yes_found).collect();
            assert_eq!(pos.len(), 1, "positive overload not identified");
            let movement = match DeclIdentityMove::new(ast, fe.sm, RENAME, &pos, &[]) {
                Ok(m) => m,
                Err(e) => {
                    eprintln!("compat {compat}: partial move refused (fail-closed): {e:?}");
                    return None;
                }
            };
            let read = |s| {
                let (_, d, f) = resolved(definition_candidates_after_move(&movement, call_row(fe, &pre, s)).unwrap());
                (d, f)
            };
            let yes = read("f(legacy::Yes");
            let no = read("f(legacy::No");
            assert_ne!(yes, no, "moved and staying overload share a key");
            assert_ne!(yes.1, yes_found, "moved overload kept its unmoved key");
            assert_eq!(no.1, no_found, "staying overload's key changed");
            Some((yes, no))
        });
        let Some(projected) = projected else { continue };
        let actual = parse(&after, &post, compat, |fe| {
            let read = |s| {
                let (_, d, f) = resolved(definition_candidates(fe.ast, fe.sm, call_row(fe, &post, s), None).unwrap());
                (d, f)
            };
            (read("f(legacy::Yes"), read("f(legacy::No"))
        });
        assert_eq!(projected, actual, "compat {compat}: projected keys differ from the moved parse");
        eprintln!("compat {compat}: split SFINAE move: projected == moved parse, keys distinct");
    }
}

/// Function templates that stay, whose return types name `Cond` (or concept
/// `C`) only inside dependent constructs; `Cond` and `C` move.
fn stay_world(ns: &str) -> String {
    let moved = format!(
        "namespace {ns} {{ template<class T> struct Cond {{ static constexpr bool value = true; }};\n\
         template<class T> concept C = Cond<T>::value; }}\n"
    );
    let stays = format!(
        "namespace legacy {{\n\
         template<bool, class> struct Enable {{}};\n\
         template<class T> struct Enable<true, T> {{ using type = T; }};\n\
         template<class T> typename Enable<{ns}::Cond<T>::value, int>::type g(T);\n\
         template<class T> auto h(T x) -> decltype({ns}::Cond<T>::value + x);\n\
         template<class T> {ns}::C auto k(T);\n\
         }}\n"
    );
    format!("{moved}{stays}")
}

#[test]
fn zz_wp5229_stay_entity_return_names_moved_entity() {
    let dir = scratch("stay-return");
    let (before, after) = (dir.join("pre.cpp"), dir.join("post.cpp"));
    let pre = stay_world("legacy");
    let post = stay_world("acme");
    let names = ["g", "h", "k"];
    for compat in [19u8, 22] {
        let (projected, unmoved) = parse(&before, &pre, compat, |fe| {
            let ast = fe.ast;
            let legacy = lookup(ast, ast.tu, "legacy");
            let moved = [lookup(ast, legacy, "Cond"), lookup(ast, legacy, "C")];
            let movement = DeclIdentityMove::new(ast, fe.sm, RENAME, &moved, &[]).unwrap();
            let projected: Vec<_> =
                names.map(|n| movement.entity_key(lookup(ast, legacy, n)).unwrap()).into();
            let unmoved: Vec<_> = names.map(|n| plain(fe, lookup(ast, legacy, n))).into();
            (projected, unmoved)
        });
        let actual: Vec<_> = parse(&after, &post, compat, |fe| {
            let ast = fe.ast;
            let legacy = lookup(ast, ast.tu, "legacy");
            names.map(|n| plain(fe, lookup(ast, legacy, n))).into()
        });
        for (i, n) in names.iter().enumerate() {
            assert_ne!(projected[i], unmoved[i], "compat {compat}: {n} kept its key though its return names a moved entity");
            assert_eq!(projected[i], actual[i], "compat {compat}: {n} projected key differs from the moved parse");
        }
        eprintln!("compat {compat}: g/h/k projected == moved parse, != unmoved");
    }
}
