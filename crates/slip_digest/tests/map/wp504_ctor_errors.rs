//! Kiln AST §8.6, WP-504. Record the recovery shapes at this pin separately
//! from the verification invariant. No recovery shape establishes completeness.
use std::cell::Cell;

use slip_digest::map::{map_unit, map_unit_owned};
use slip_digest::{Detail, Options, ReadOnly};
use slip_kiln::kiln::ast::decl::CtorInitKind::{Base, Delegating, Field};
use slip_kiln::kiln::ast::decl::{CtorInit, CtorInitKind, DeclFlags, DeclKind};
use slip_kiln::parse_observer_with;
use slip_model::Phase;
use slip_model::keys::RuleTable;
use slip_model::transform::Ownership;

#[path = "../../../../tests/common/ctor_errors.rs"]
mod cases;

use cases::{BASE, Case, DELEGATION, DMI, DUPLICATE, IMPLICIT, MEMBER, MISSING, TEMPLATE};

type Entry = (CtorInitKind, u8);
const FIELD_0: Entry = (Field, 0);
const FIELD_1: Entry = (Field, 1);
const DEFAULT: Entry = (Field, CtorInit::IMPLICIT);

fn inspect(src: &str, diagnosed: bool, expected: &[Entry]) {
    let f = super::Fixture::new("wp504");
    f.write("r.cpp", src);
    let observer = f.observer(&["c++", "-std=c++17", "r.cpp"]);
    let owned = Ownership { owned: vec![super::bytes(&f.root)], readonly: vec![], rebuilt: vec![] };
    let mut parse = super::written();
    parse.pp_record = true;
    let (_, ran) = parse_observer_with(&observer, Phase::Map, 0, parse, |unit| {
        assert_eq!(unit.errors(), u32::from(diagnosed), "{src}");
        let ast = unit.ast();
        // For templates inspect the instantiated constructor, not its pattern.
        let mut bodies = ast.decls.ids().filter(|&id| {
            let n = ast.decls.get(id);
            n.kind() == DeclKind::CXXConstructor
                && !n.has(DeclFlags::IMPLICIT)
                && ast.decls.function(id).unwrap().body.is_some()
                && ast.pattern_mem_inits(id).is_none()
        });
        let ctor = bodies.next().expect("defined constructor");
        assert_eq!(bodies.next(), None, "{src}");
        assert!(!ast.decls.get(ctor).has(DeclFlags::INVALID), "{src}");
        let entries: Vec<_> = ast.ctor_inits(ctor).map(|i| (i.kind, i.written_index)).collect();
        assert_eq!(entries, expected, "{src}");
        let rules = RuleTable::empty();
        let options = Options {
            rules: &rules,
            read_only: ReadOnly::EVERY_FILE,
            existing: &[],
            existing_local: &[],
            existing_openings: &[],
            detail: Detail::None,
            names: false,
            rule_use: false,
            reach_net: false,
            tokens: &[],
            owned_lists: false,
            symbols: false,
        };
        // Use a real file on the front-end thread. The walk asks for its
        // subject path on the clean control. Even walking a diagnosed
        // unit and then throwing the result away must fail the test.
        for ownership in [false, true] {
            let reads = Cell::new(0);
            let subject = |path: &[u8]| {
                reads.set(reads.get() + 1);
                path.to_vec()
            };
            let result = if ownership {
                map_unit_owned(unit, &owned, &subject)
            } else {
                map_unit(unit, &options, &subject)
            };
            assert_eq!(reads.get() == 0, diagnosed, "owned={ownership}: {src}");
            assert_eq!(
                result.transpose().unwrap().is_none(),
                diagnosed,
                "owned={ownership}: {src}"
            );
        }
    })
    .unwrap();
    ran.expect("parse callback ran");
}

fn check(case: &Case, clean: &[Entry], failed: &[Entry]) {
    let [good, bad, other] = case.sources();
    inspect(&good, false, clean);
    inspect(&bad, true, failed);
    inspect(&other, true, failed);
}

#[test]
fn wp504_unknown_member_leaves_a_nonempty_prefix() {
    check(&MISSING, &[FIELD_0, FIELD_1], &[FIELD_0]);
}

#[test]
fn wp504_failed_base_leaves_a_nonempty_suffix() {
    check(&BASE, &[(Base, 0), FIELD_1], &[FIELD_1]);
}

#[test]
fn wp504_failed_member_still_appears_in_the_list() {
    check(&MEMBER, &[FIELD_0, FIELD_1], &[FIELD_0, FIELD_1]);
}

#[test]
fn wp504_duplicate_empties_the_list() {
    check(&DUPLICATE, &[FIELD_0, FIELD_1], &[]);
}

#[test]
fn wp504_implicit_default_initialization_also_disappears() {
    check(&IMPLICIT, &[DEFAULT, FIELD_0, FIELD_1], &[FIELD_0]);
}

#[test]
fn wp504_failed_delegation_remains() {
    check(&DELEGATION, &[(Delegating, 0)], &[(Delegating, 0)]);
}

#[test]
fn wp504_failed_instantiated_constructor_keeps_the_member() {
    check(&TEMPLATE, &[FIELD_0, FIELD_1], &[FIELD_0, FIELD_1]);
}

#[test]
fn wp504_failed_default_member_initializer_disappears() {
    check(&DMI, &[FIELD_0, DEFAULT], &[FIELD_0]);
}
