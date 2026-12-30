//! WP-802: every planner that reads a recorded lookup set refuses, or records as
//! unknown, one that Kiln marks as not whole (`slip_kiln::whole_sets`). Each test has the
//! same program without the mark beside it.

use slip_digest::query::Keys;
use slip_kiln::kiln::ast::Ast;
use slip_kiln::kiln::ast::written_refs::FOUND_INCOMPLETE_UNMAPPED;
use slip_kiln::kiln::source::FileId;
use slip_kiln::snippet::{Extra, Snippet, mark_lookup_sets, parse_amended};
use slip_model::migrate::{AdlUseEntry, MigrateRule};
use slip_model::migrate_survey::FACT_KIND_ADL_USES;
use slip_model::refused_unit;
use slip_model::transform::Ownership;

use super::{FileCache, FriendTies, NsCache, holds, keyless, survey_adl, survey_owned_refs};

/// What each reader makes of one unit.
struct Read {
    holds: Result<usize, String>,
    ties: Result<usize, String>,
    uses: Vec<AdlUseEntry>,
    owned_incomplete: bool,
    reaching: usize,
}

fn read(src: &str, std: &str, amend: impl FnOnce(&mut Ast)) -> Read {
    let files = [("m.cpp", src)];
    let snippet = Snippet { files: &files, main: "m.cpp", include: &[""], std };
    parse_amended(&snippet, &Extra::default(), amend, |p| {
        assert_eq!(p.errors, 0, "{}", p.diagnostics);
        let (ast, unit) = (p.ast, p.unit());
        let path = |f: FileId| if f == p.main_file { b"/src/m.cpp".to_vec() } else { Vec::new() };
        let input = slip_digest::Input { ast, sm: p.sm, subject_path: &path, inclusions: None };
        let rule = MigrateRule::parse("legacy", "acme").unwrap();
        let owned = vec![b"/src".to_vec()];
        let ownership = Ownership { owned, readonly: Vec::new(), rebuilt: Vec::new() };
        let mut keys = Keys::new(&input);
        let mut ns = NsCache::new(&rule);
        let mut files = FileCache::new(&ownership, &path);
        let mut ties = FriendTies::default();
        let use_ties = keyless::use_ties(unit, &mut keys, &mut ns, &mut files, &mut ties);
        let held = holds::collect(
            unit,
            &rule,
            false,
            &mut keys,
            &mut ns,
            &mut files,
            &mut FriendTies::default(),
        );
        let refs = slip_kiln::written::all_written_refs(unit);
        let (_, uses) = survey_adl::collect(unit, &refs, &rule, &mut keys, &mut ns, &mut files);
        let owned = survey_owned_refs::collect(unit, &mut keys, &mut ns, &mut files);
        let sets = ast.written_refs.iter().filter_map(|(id, _)| {
            slip_kiln::whole_sets::WholeSets::whole_adl_set(&ast.written_refs, id)
        });
        Read {
            holds: held.map(|facts| facts.into_rows().count()),
            ties: use_ties.map(|()| ties.by_keyless_unit.len()),
            uses: uses.into_values().flat_map(|f| f.uses).collect(),
            owned_incomplete: owned.values().any(|f| f.incomplete),
            reaching: sets
                .filter(|&s| survey_adl::recorded_set_reaches_from(ast, s, &mut ns))
                .count(),
        }
    })
    .unwrap()
}

const STANDARDS: [&str; 3] = ["c++17", "c++20", "c++23"];

/// `F` befriends a function of a namespace that is not associated: one compiler searches
/// it, the others do not, and Kiln marks the set of each call and operator on an `F`.
fn program(friends: &str, uses: &str) -> String {
    format!(
        "struct Any {{ template <class T> Any(const T &); }};
int touch(...);
int operator+(Any, Any);
namespace o {{ int touch(const int &, ...); struct P; int operator+(P, int); }}
namespace legacy {{ namespace in {{ int touch(const int &, ...); struct P; int operator+(P, int); }}
struct F {{ {friends} }}; int touch(F, int, int); }}
template <class T> int call(T t) {{ return touch(t, 1, 2); }}
template <class T> int plus(T t) {{ return t + 1; }}
{uses}
"
    )
}

const FRIENDS: &str = "friend int o::touch(const int &, ...); friend int o::operator+(o::P, int);";

/// [`FRIENDS`] of a namespace under the old root, which the move touches.
const TOUCHED: &str =
    "friend int in::touch(const int &, ...); friend int in::operator+(in::P, int);";

/// A call and an operator, written and in a specialization: the holds refuse the unit and
/// name the row if the move touches the namespace that was not searched, and read the set
/// if not (WP-905). The survey records the use with no set in both cases, and counts it as
/// one that can reach the old root.
#[test]
fn a_marked_associated_set_is_refused_and_surveyed_as_unknown() {
    for std in STANDARDS {
        for (what, uses) in [
            ("call", "int a = touch(legacy::F{}, 1, 2);"),
            ("operator", "int a = legacy::F{} + 1;"),
            ("call in a specialization", "int a = call(legacy::F{});"),
            ("operator in a specialization", "int a = plus(legacy::F{});"),
        ] {
            let whole = read(&program("", uses), std, |_| {});
            assert!(whole.holds.is_ok(), "{what}, {std}: {:?}", whole.holds);
            let known: Vec<bool> = whole.uses.iter().map(|u| u.assoc_unknown).collect();
            assert!(!known.is_empty() && !known.contains(&true), "{what}, {std}: {known:?}");

            let unknown = |marked: &Read| {
                let unknown: Vec<bool> = marked.uses.iter().map(|u| u.assoc_unknown).collect();
                assert!(
                    !unknown.is_empty() && !unknown.contains(&false),
                    "{what}, {std}: {unknown:?}"
                );
            };
            let untouched = read(&program(FRIENDS, uses), std, |_| {});
            assert_eq!(untouched.holds, whole.holds, "{what}, {std}");
            unknown(&untouched);

            let touched = read(&program(TOUCHED, uses), std, |_| {});
            unknown(&touched);
            let why = touched.holds.expect_err(what);
            assert!(
                why.starts_with("lookup_unknown: ") && why.contains("not whole (not-searched;"),
                "{what}, {std}: {why}"
            );
        }
    }
}

/// A set that names nothing under the old root reaches it all the same when it is marked.
#[test]
fn a_marked_set_counts_as_reaching_the_old_root() {
    let src = |friends: &str| {
        format!(
            "int touch(...); namespace o {{ int touch(const int &, ...); }}
struct F {{ {friends} }}; int a = touch(F{{}});"
        )
    };
    for std in STANDARDS {
        assert_eq!(read(&src(""), std, |_| {}).reaching, 0, "{std}");
        let marked = src("friend int o::touch(const int &, ...);");
        assert_eq!(read(&marked, std, |_| {}).reaching, 1, "{std}");
    }
}

/// The definition-time lookup of a dependent name. No program is known whose set Kiln
/// marks, so the marks are made by hand.
#[test]
fn a_marked_definition_set_is_refused() {
    let src = "namespace legacy { struct S {}; int fn(S); template <class T> int g(T t) { return fn(t); } }";
    for std in STANDARDS {
        let whole = read(src, std, |_| {});
        assert!(whole.holds.is_ok() && whole.ties.is_ok() && !whole.owned_incomplete, "{std}");
        let marked = read(src, std, |ast| mark_lookup_sets(ast, FOUND_INCOMPLETE_UNMAPPED));
        let holds = marked.holds.expect_err("holds");
        let said = refused_unit::words(&holds);
        assert!(
            said.starts_with("ordinary_lookup_unknown: ") && said.ends_with("candidate-unmapped"),
            "{std}: {holds}"
        );
        // WP-1007 §1: the refusal has the place of the call.
        let call = format!("\nrefused unit at {} ", src.find("fn(t)").unwrap());
        assert!(holds.contains(&call), "{std}: {holds}");
        let ties = marked.ties.expect_err("ties");
        assert!(
            ties.starts_with("unit_unknown: ") && ties.contains("candidate-unmapped"),
            "{ties}"
        );
        assert!(marked.owned_incomplete, "{std}: the file's references are incomplete");
    }
}

/// A row of a read-only file that names nothing of either root is kept for the survey
/// when its associated set is marked, because the set can reach the old root. The use is
/// then recorded with no set.
#[test]
fn wp802_a_marked_set_in_a_read_only_file_is_surveyed() {
    let header = |friends: &str| {
        format!(
            "namespace o {{ int touch(const int &, ...); }}
namespace d {{ struct F {{ {friends} }}; int touch(F); }}
inline int a() {{ return touch(d::F{{}}); }}"
        )
    };
    let uses = |header: &str, std| {
        let files = [("dep.h", header), ("m.cpp", "#include \"dep.h\"\n")];
        let snippet = Snippet { files: &files, main: "m.cpp", include: &[""], std };
        parse_amended(
            &snippet,
            &Extra::default(),
            |_| {},
            |p| {
                assert_eq!(p.errors, 0, "{}", p.diagnostics);
                let path = |f: FileId| {
                    let file: &[u8] = if f == p.main_file { b"/src/m.cpp" } else { b"/dep/dep.h" };
                    file.to_vec()
                };
                let input = slip_digest::Input {
                    ast: p.ast,
                    sm: p.sm,
                    subject_path: &path,
                    inclusions: None,
                };
                let rule = MigrateRule::parse("legacy", "acme").unwrap();
                let owned = vec![b"/src".to_vec()];
                let ownership = Ownership { owned, readonly: Vec::new(), rebuilt: Vec::new() };
                let mut keys = Keys::new(&input);
                let mut ns = NsCache::new(&rule);
                let mut files = FileCache::new(&ownership, &path);
                let mut rows = std::collections::BTreeMap::new();
                super::collect_survey_rows(
                    p.unit(),
                    &rule,
                    &[],
                    &mut keys,
                    &mut ns,
                    &mut files,
                    &mut rows,
                )
                .unwrap();
                let rows = rows.remove(&b"/dep/dep.h"[..]).unwrap_or_default();
                rows.iter().filter(|r| r.kind == FACT_KIND_ADL_USES).count()
            },
        )
        .unwrap()
    };
    for std in STANDARDS {
        assert_eq!(uses(&header(""), std), 0, "{std}: the whole set reaches nothing");
        let marked = header("friend int o::touch(const int &, ...);");
        assert_eq!(uses(&marked, std), 1, "{std}: the marked set");
    }
}
