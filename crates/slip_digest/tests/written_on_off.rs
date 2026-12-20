//! `slip_kiln::ParseOptions::written` changes nothing the digest reads
//! but the ledger's cause (work package WP-067, fix round 1;
//! `spec/model.md` §8.4; WP-156 fix round 3, L0): over a unit with
//! standard headers, macros, templates, default arguments and an
//! inheriting constructor, the declaration arena and the shard are the
//! same with the written-reference and declaration-extent tables recorded
//! and without them, and the `slip_digest::digest` output without them
//! differs from the output with them in operand units and substitution
//! units alone: the site-9 entries of the ledger are written with the
//! table (WP-156 fix round 3, L5), and without it the operand unit of
//! `<order>` is indeterminate with `kiln/written-refs-not-recorded`; with
//! the table Slip turns Kiln's substitution keys on (WP-267,
//! `spec/digest.md` §2.5) and every committed key of a read kind has a unit,
//! and without it one sentinel stands for them, indeterminate with
//! `substitution/off`.
//!
//! The parse is the production one (`parse_observer_with`), in a tree
//! under the work root (`common::work_root()`); `slip_kiln`'s own test of this
//! (`crates/slip_kiln/tests/written.rs`) cannot call the digest.

mod common;

use slip_digest::{Detail, Input, Options};
use slip_kiln::{ParseOptions, parse_observer_with};
use slip_model::keys::RuleTable;
use slip_model::{Command, Digest, FileRef, Language, Observer, Origin, Phase, Status};

const HEADER: &str = "\
#pragma once
#define M(x) x + 1
template <class T> struct B { T t; int dm = 3; B() {} B(int) {} void m(int y = 2) {} };
struct Base { Base(int); };
struct Der : Base { using Base::Base; int k = M(2); };
";

const MAIN: &str = "\
#include \"h.h\"
#include <vector>
#include <string>
namespace n { struct S { int a; }; void f(S); }
template <class T> void g(T x) { f(x); }
int main() { B<int> b; b.m(); B<long> c(1); n::S s{1}; g(s); std::vector<std::string> v; \
v.push_back(\"x\"); Der d(1); return M(b.t); }
";

fn run_once(
    observer: &Observer,
    written: bool,
) -> (slip_model::Shard, (slip_digest::Output, usize)) {
    let mut options = ParseOptions::default();
    options.written = written;
    let (shard, out) = parse_observer_with(observer, Phase::Map, 1, options, |unit| {
        let (ast, sm) = (unit.ast(), unit.sm());
        let rules = RuleTable::empty();
        let path = |_: slip_kiln::kiln::source::FileId| Vec::new();
        std::thread::scope(|scope| {
            std::thread::Builder::new()
                .stack_size(slip_digest::STACK_SIZE)
                .spawn_scoped(scope, || {
                    let input = Input { ast, sm, subject_path: &path, inclusions: None };
                    let options = Options {
                        rules: &rules,
                        read_only: slip_digest::ReadOnly::NO_FILE,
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
                    (slip_digest::digest(&input, &options), ast.decls.len())
                })
                .unwrap()
                .join()
                .unwrap()
        })
    })
    .unwrap();
    assert_eq!(shard.outcome.status, Status::Ok, "{:?}", shard.outcome);
    (shard, out.expect("a parse happened"))
}

fn observer(dir: &std::path::Path) -> Observer {
    let argv =
        ["clang++", "-std=c++20", "main.cpp"].iter().map(|s| s.as_bytes().to_vec()).collect();
    Observer {
        id: Digest([7; 32]),
        command: Command {
            directory: dir.to_str().unwrap().as_bytes().to_vec(),
            argv,
            env: Vec::new(),
        },
        language: Language::Cxx,
        main: FileRef { path: Vec::new(), size: 0, content: Digest([0; 32]) },
        cost_hint: 1,
        origins: vec![Origin { configuration: 0, entry: 0 }],
    }
}

#[test]
fn wp067_written_changes_only_the_ledger_cause() {
    let dir = case_scratch::Scratch::from_root(common::work_root, "written-on-off").unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let dir = std::fs::canonicalize(&dir).unwrap();
    std::fs::write(dir.join("h.h"), HEADER).unwrap();
    std::fs::write(dir.join("main.cpp"), MAIN).unwrap();
    let observer = observer(&dir);
    let (off_shard, (off_digest, off_decls)) = run_once(&observer, false);
    let (on_shard, (on_digest, on_decls)) = run_once(&observer, true);
    assert!(off_decls > 10_000, "the standard headers were parsed: {off_decls}");
    assert_eq!(on_decls, off_decls, "the declaration arena");
    assert_eq!(on_shard.to_bytes(), off_shard.to_bytes(), "the shard");
    // Every unit that is no operand unit is the same with and without the
    // table, but the units the site-9 entries' references demand (L5: a
    // written name's entity has its unit), which only the table adds.
    let (on_plain, off_plain) = (plain(&on_digest), plain(&off_digest));
    let name = |k: [u8; 32]| {
        on_digest.names.iter().find(|(n, _)| n.0 == k).map_or_else(String::new, |(_, s)| s.clone())
    };
    let lost: Vec<_> = off_plain.iter().filter(|u| !on_plain.contains(u)).collect();
    assert!(lost.is_empty(), "every unit without the table is the same with it: {lost:?}");
    // WP-156 fix round 4 (ruling 1): the satisfaction of `assignable_from`
    // for `std::vector<bool>`'s iterators has its own rows (Kiln §18.9),
    // site-9 entries of the concept's operand unit, which name the
    // implicit assignment operators.
    let mut added: Vec<String> =
        on_plain.iter().filter(|u| !off_plain.contains(u)).map(|u| name(u.0)).collect();
    added.sort();
    assert_eq!(
        added,
        [
            "__builtin_va_list",
            "std::_Bit_const_iterator::operator=(const std::_Bit_const_iterator &)",
            "std::_Bit_const_iterator::operator=(const std::_Bit_const_iterator &)::<exception_spec>",
            "std::_Bit_const_iterator::operator=(std::_Bit_const_iterator &&)",
            "std::_Bit_const_iterator::operator=(std::_Bit_const_iterator &&)::<exception_spec>",
            "std::_Bit_iterator::operator=(const std::_Bit_iterator &)",
            "std::_Bit_iterator::operator=(const std::_Bit_iterator &)::<exception_spec>",
            "std::_Bit_iterator::operator=(std::_Bit_iterator &&)",
            "std::_Bit_iterator::operator=(std::_Bit_iterator &&)::<exception_spec>",
        ],
        "the units only a site-9 entry demands"
    );
    let order: Vec<_> =
        off_digest.names.iter().filter(|(_, s)| s == "<order>::<operands>").collect();
    assert_eq!(order.len(), 1, "the operand unit of `<order>` without the table");
    let not_recorded = slip_digest::Cause::Unsupported("kiln/written-refs-not-recorded");
    assert!(
        off_digest.causes.iter().any(|(k, c)| *k == order[0].0 && *c == not_recorded),
        "the ledger's cause: {:?}",
        off_digest.causes
    );
    assert!(on_digest.causes.iter().all(|(_, c)| *c != not_recorded), "{:?}", on_digest.causes);
    assert_substitution_presence(&off_digest, &on_digest);
    assert!(
        on_digest
            .names
            .iter()
            .filter(|(_, s)| {
                !s.ends_with("::<operands>") && !is_substitution(s) && !added.contains(s)
            })
            .all(|n| off_digest.names.contains(n)),
        "the names"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

fn assert_substitution_presence(off_digest: &slip_digest::Output, on_digest: &slip_digest::Output) {
    // WP-267: the substitution units with the table, the sentinel without.
    let off = slip_digest::Cause::Unaccounted("substitution/off");
    let sentinels: Vec<_> =
        off_digest.names.iter().filter(|(_, s)| s.starts_with("<substitution")).collect();
    assert_eq!(sentinels.len(), 1, "one sentinel without the table: {sentinels:?}");
    assert!(
        off_digest.causes.iter().any(|(k, c)| *k == sentinels[0].0 && *c == off),
        "the sentinel's cause"
    );
    assert!(on_digest.causes.iter().all(|(_, c)| *c != off), "{:?}", on_digest.causes);
    for prefix in SUBSTITUTION_UNITS {
        assert!(on_digest.names.iter().any(|(_, s)| s.starts_with(prefix)), "{prefix}");
        assert!(off_digest.names.iter().all(|(_, s)| !s.starts_with(prefix)), "{prefix}");
    }
    // WP-332 reads discarded deductions written by Kiln WP-4670 PR4.
    // Their units still carry any individual gaps. Kiln WP-4742 supplies
    // the pattern coordinates of their entries.
    let unread_kind = slip_digest::Cause::Unaccounted("substitution/kind");
    assert!(
        on_digest.causes.iter().all(|(_, cause)| *cause != unread_kind),
        "{:?}",
        on_digest.causes
    );
    for (key, name) in &on_digest.names {
        if name.starts_with(DEDUCTION_UNIT) {
            assert!(
                on_digest
                    .digests
                    .groups
                    .iter()
                    .flat_map(|g| g.units.iter().flatten())
                    .any(|u| u.key == *key && u.is_substitution_attempt()),
                "{name}"
            );
        }
    }
}

const DEDUCTION_UNIT: &str = "bindings in deduction of ";

/// The names of typed substitution units (`spec/digest.md` §2.5).
const SUBSTITUTION_UNITS: [&str; 7] = [
    "bindings in the match of ",
    "bindings in alias ",
    "bindings in default argument ",
    "bindings in the satisfaction of ",
    DEDUCTION_UNIT,
    "bindings in the base-clause of ",
    // Kiln WP-4996: `std::__new_allocator<T>::_M_max_size()`'s body,
    // instantiated for constant evaluation (`ConstexprBody`).
    "bindings in the constant-evaluated body of ",
];

/// Kiln WP-4996's `VarInit` units: none in this fixture.
const VAR_INIT_UNIT: &str = "bindings in the initializer of ";

fn is_substitution(name: &str) -> bool {
    name.starts_with("<substitution")
        || name.starts_with(VAR_INIT_UNIT)
        || SUBSTITUTION_UNITS.iter().any(|&prefix| name.starts_with(prefix))
}

/// The (key, digest) of every unit of `o` that is no operand unit and no
/// substitution unit or sentinel. The operand units: with the table, the
/// ledger's site-9 entries (WP-156 fix round 3, L5); without it, none of
/// those, and the operand unit of `<order>` with the ledger's cause (L0).
/// The substitution units: with the table, one per committed key;
/// without it, the sentinel `substitution/off` (WP-267).
fn plain(o: &slip_digest::Output) -> Vec<([u8; 32], [u8; 32])> {
    let operands = |k: [u8; 32]| {
        o.names.iter().any(|(n, s)| n.0 == k && (s.ends_with("::<operands>") || is_substitution(s)))
    };
    let mut v: Vec<([u8; 32], [u8; 32])> = o
        .digests
        .groups
        .iter()
        .flat_map(|g| g.units.iter().flatten())
        .map(|u| (u.key.0, u.digest.0))
        .filter(|u| !operands(u.0))
        .collect();
    v.sort_unstable();
    v
}

// spec/harness.md §11.5: this crate's work directories follow the rule.
#[test]
fn s11_5_work_root() {
    common::work_root::assert_work_root();
}

#[path = "../../../tests/common/scratch.rs"]
mod case_scratch;

#[test]
fn wp325_written_destructor_names_preserve_ordinary_digest_parity() {
    let root =
        case_scratch::Scratch::from_root(common::work_root, "destructor-written-on-off").unwrap();
    let dir = root.canonicalized().unwrap();
    std::fs::write(
        dir.join("main.cpp"),
        "\
struct Impl { ~Impl() {} };
using Alias = Impl;
template<class T> void release(Impl *p) { p->~Alias(); }
template<int N> struct X {};
int f(int);
template<class T> void destroy(T t, X<8> *q) { q->~X<sizeof(sizeof(f(t)))>(); }
",
    )
    .unwrap();
    let observer = observer(&dir);
    let (off_shard, (off, off_decls)) = run_once(&observer, false);
    let (on_shard, (on, on_decls)) = run_once(&observer, true);
    assert_eq!(off_decls, on_decls);
    assert_eq!(off_shard.to_bytes(), on_shard.to_bytes());
    assert_eq!(plain(&off), plain(&on));
    let cause = slip_digest::Cause::Unaccounted("spelling/destructor-name");
    assert!(on.causes.iter().all(|&(_, c)| c != cause), "{:?}", on.causes);
    assert!(
        on.names
            .iter()
            .any(|(_, name)| name.contains(" release(") && name.ends_with("::<operands>")),
        "{:?}",
        on.names
    );
}
