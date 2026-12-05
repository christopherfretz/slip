//! Pure unit tests for WP-172 item 7 (`slip_reduce::existing`):
//! state table (`plain`, `unlisted`, `covered`, `whole`, `members`), W1–W6,
//! produced-key exclusion, normal form with `given`/`given_local`, `v > 1`
//! multi-blob unions, order-independence / split-merge invariance, and errors.

use slip_model::Digest;
use slip_model::declared::ExistingLocal;
use slip_model::digests::SCHEME;
use slip_model::keys::{Key, KeyKind, Name, Parent, Rule, RuleTable};
use slip_model::owned_lists::{Entry, OwnedList, Space};
use slip_reduce::existing::{Amend, Enumerated, Peak, ReviewLine, Selected, Spaces};

fn ident(s: &str) -> Name {
    Name::Identifier(s.as_bytes().to_vec())
}

fn ns(parent: Parent, name: &str) -> Key {
    Key { kind: KeyKind::Namespace, parent, name: ident(name), disc: None }
}

fn anon_ns(parent: Parent) -> Key {
    Key { kind: KeyKind::Namespace, parent, name: Name::Anonymous, disc: None }
}

fn fn_key(parent: &Key, name: &str, tag: u8) -> Key {
    Key {
        kind: KeyKind::Function,
        parent: Parent::Unit(parent.id()),
        name: ident(name),
        disc: Some(Digest([tag; 32])),
    }
}

fn entry(key: Digest, line: u64, column: u64, name: &str) -> Entry {
    Entry { key, line, column, name: name.to_owned() }
}

fn make_list(file: &str, mut spaces: Vec<Space>) -> (Digest, OwnedList) {
    spaces.sort_by_key(|s| s.space.id());
    for sp in &mut spaces {
        sp.wide.sort_by_key(|e| e.key);
        sp.local.sort_by_key(|e| e.key);
    }
    let list = OwnedList { scheme: SCHEME, file: file.as_bytes().to_vec(), spaces };
    let id = slip_model::hash::content_digest(&list.to_bytes());
    (id, list)
}

fn relocate_ns(from_parent: Parent, from: &str, to_parent: Parent, to: &str) -> Rule {
    // Rule undoes relocation: post `(to_parent, to)` -> pre `(from_parent, from)`.
    Rule {
        parent: to_parent,
        kind: KeyKind::Namespace,
        name: ident(to),
        disc: None,
        to_parent: from_parent,
        to_name: ident(from),
    }
}

fn run_enum(lists: &[(Digest, OwnedList)], rules: &RuleTable, amend: &Amend<'_>) -> Enumerated {
    let mut sp = Spaces::new();
    for (id, list) in lists {
        sp.add(id, list).unwrap();
    }
    let decided = sp.decide(rules, amend).unwrap();
    let mut sel = Selected::new();
    for (_, list) in lists {
        decided.select(list, &mut sel);
    }
    decided.finish(vec![sel])
}

/// W1..W6, deep namespace chains, shared vs born-new namespaces, unnamed
/// namespaces, `plain` spaces, and `covered` dropping.
#[allow(clippy::too_many_lines, reason = "sweeps W1-W6 and every Space state")]
#[test]
fn wp172_item7_states_and_w1_to_w6() {
    let legacy = ns(Parent::Root, "legacy");
    let legacy_detail = ns(Parent::Unit(legacy.id()), "detail");
    let acme = ns(Parent::Root, "acme");
    let acme_detail = ns(Parent::Unit(acme.id()), "detail");
    let acme_detail_impl = ns(Parent::Unit(acme_detail.id()), "impl");
    let acme_detail_impl_deep = ns(Parent::Unit(acme_detail_impl.id()), "deep");
    let acme_newlib = ns(Parent::Unit(acme.id()), "newlib");
    let acme_newlib_sub = ns(Parent::Unit(acme_newlib.id()), "sub");
    let acme_unopened = ns(Parent::Unit(acme.id()), "unopened");
    let acme_anon = anon_ns(Parent::Unit(acme.id()));
    let other = ns(Parent::Root, "other");

    let k_acme_x = fn_key(&acme, "x", 1).id();
    let k_detail_d = fn_key(&acme_detail, "d", 2).id();
    let k_detail_loc = fn_key(&acme_detail, "dl", 3).id();
    let k_impl_f = fn_key(&acme_detail_impl, "f", 4).id();
    let k_deep_g = fn_key(&acme_detail_impl_deep, "g", 5).id();
    let k_newlib_n = fn_key(&acme_newlib, "n", 6).id();
    let k_newlib_sub_s = fn_key(&acme_newlib_sub, "s", 7).id();
    let k_unopened_u = fn_key(&acme_unopened, "u", 8).id();
    let k_anon_a = fn_key(&acme_anon, "a", 9).id();
    let k_other_o = fn_key(&other, "o", 10).id();

    let l1 = make_list(
        "/src/a.cpp",
        vec![
            Space { space: legacy.clone(), opened: true, wide: vec![], local: vec![] },
            Space { space: legacy_detail.clone(), opened: true, wide: vec![], local: vec![] },
            Space {
                space: acme.clone(),
                opened: true,
                wide: vec![entry(k_acme_x, 1, 1, "acme::x()")],
                local: vec![],
            },
            Space {
                space: acme_detail.clone(),
                opened: true,
                wide: vec![entry(k_detail_d, 2, 1, "acme::detail::d()")],
                local: vec![entry(k_detail_loc, 3, 1, "acme::detail::dl()")],
            },
            Space {
                space: acme_detail_impl.clone(),
                opened: true,
                wide: vec![entry(k_impl_f, 4, 1, "acme::detail::impl::f()")],
                local: vec![],
            },
            Space {
                space: acme_detail_impl_deep.clone(),
                opened: true,
                wide: vec![entry(k_deep_g, 5, 1, "acme::detail::impl::deep::g()")],
                local: vec![],
            },
            Space {
                space: acme_newlib.clone(),
                opened: true,
                wide: vec![entry(k_newlib_n, 6, 1, "acme::newlib::n()")],
                local: vec![],
            },
            Space {
                space: acme_newlib_sub.clone(),
                opened: true,
                wide: vec![entry(k_newlib_sub_s, 7, 1, "acme::newlib::sub::s()")],
                local: vec![],
            },
            Space {
                space: acme_unopened.clone(),
                opened: false,
                wide: vec![entry(k_unopened_u, 8, 1, "acme::unopened::u()")],
                local: vec![],
            },
            Space {
                space: acme_anon.clone(),
                opened: true,
                wide: vec![],
                local: vec![entry(k_anon_a, 9, 1, "acme::(anonymous)::a()")],
            },
            Space {
                space: other.clone(),
                opened: true,
                wide: vec![entry(k_other_o, 10, 1, "other::o()")],
                local: vec![],
            },
        ],
    );

    let rules =
        RuleTable::new(vec![relocate_ns(Parent::Root, "legacy", Parent::Root, "acme")]).unwrap();

    // Default enumeration:
    // - `other`, `legacy`, `legacy::detail`: Plain (not moved)
    // - `acme`: Members (W2: matched) -> k_acme_x
    // - `acme::detail`: Members (W3: legacy::detail is in T) -> k_detail_d, (k_detail_loc, /src/a.cpp)
    // - `acme::detail::impl`: Whole (W1..W6 all hold; nested `deep` is Covered -> dropped!)
    // - `acme::newlib`: Whole (nested `sub` is Covered -> dropped!)
    // - `acme::unopened`: Members (W1: opened == false) -> k_unopened_u
    // - `acme::(anonymous)`: Members (W1: anonymous) -> (k_anon_a, /src/a.cpp)
    let res = run_enum(std::slice::from_ref(&l1), &rules, &Amend::default());

    let mut want_existing =
        vec![k_acme_x, k_detail_d, acme_detail_impl.id(), acme_newlib.id(), k_unopened_u];
    want_existing.sort();
    assert_eq!(res.existing, want_existing);
    let mut want_local = vec![
        ExistingLocal { key: k_detail_loc, file: b"/src/a.cpp".to_vec() },
        ExistingLocal { key: k_anon_a, file: b"/src/a.cpp".to_vec() },
    ];
    want_local.sort();
    assert_eq!(res.existing_local, want_local);
    assert_eq!(res.whole_count(), 2);
    assert_eq!(res.peak, Peak { lists: 1, spaces: 11, entries: 7 });

    // Review counts for `whole` spaces:
    let whole_impl = res
        .review
        .iter()
        .find(|r| matches!(r, ReviewLine::Whole { key, .. } if *key == acme_detail_impl.id()))
        .unwrap();
    assert_eq!(
        whole_impl,
        &ReviewLine::Whole {
            key: acme_detail_impl.id(),
            name: "acme::detail::impl".to_owned(),
            spaces: 1,
            entries: 2,
        }
    );

    // W5 (`members` on `acme::newlib`): expands `acme::newlib` to `k_newlib_n`,
    // while its child `acme::newlib::sub` becomes Whole on its own!
    let res_m = run_enum(
        std::slice::from_ref(&l1),
        &rules,
        &Amend { members: &[acme_newlib.id()], ..Amend::default() },
    );
    assert!(!res_m.existing.contains(&acme_newlib.id()));
    assert!(res_m.existing.contains(&k_newlib_n));
    assert!(res_m.existing.contains(&acme_newlib_sub.id()));
    assert!(!res_m.existing.contains(&k_newlib_sub_s));

    // W6 (`members_only: true`): no namespace is whole; every deep member is listed!
    let res_mo = run_enum(&[l1], &rules, &Amend { members_only: true, ..Amend::default() });
    assert_eq!(res_mo.whole_count(), 0);
    let mut want_mo =
        vec![k_acme_x, k_detail_d, k_impl_f, k_deep_g, k_newlib_n, k_newlib_sub_s, k_unopened_u];
    want_mo.sort();
    assert_eq!(res_mo.existing, want_mo);
    assert_eq!(res_mo.existing_local, want_local);
}

/// W4 (rule targeting or leaving a space in `under(n)`) and produced-key exclusion.
#[test]
fn wp172_item7_w4_and_produced_key_exclusion() {
    let acme = ns(Parent::Root, "acme");
    let acme_sub = ns(Parent::Unit(acme.id()), "sub");
    let acme_sub_inner = ns(Parent::Unit(acme_sub.id()), "inner");
    let acme_clean = ns(Parent::Unit(acme.id()), "clean");
    let legacy = ns(Parent::Root, "legacy");
    let legacy_sub = ns(Parent::Unit(legacy.id()), "sub");
    let legacy_sub_inner = ns(Parent::Unit(legacy_sub.id()), "inner");

    let k_stay = fn_key(&acme_sub_inner, "stay", 1);
    let k_renamed = fn_key(&acme_sub_inner, "old_name", 2);
    let k_arrived = fn_key(&acme_sub_inner, "arrived", 3);
    let k_clean_f = fn_key(&acme_clean, "f", 4);

    let list = make_list(
        "/src/a.cpp",
        vec![
            Space { space: acme.clone(), opened: true, wide: vec![], local: vec![] },
            Space { space: acme_sub.clone(), opened: true, wide: vec![], local: vec![] },
            Space {
                space: acme_sub_inner.clone(),
                opened: true,
                wide: vec![
                    entry(k_stay.id(), 1, 1, "acme::sub::inner::stay()"),
                    entry(k_renamed.id(), 2, 1, "acme::sub::inner::old_name()"),
                ],
                local: vec![],
            },
            Space {
                space: acme_clean.clone(),
                opened: true,
                wide: vec![entry(k_clean_f.id(), 3, 1, "acme::clean::f()")],
                local: vec![],
            },
        ],
    );

    // Case A: rule leaves `acme::sub::inner` (`to_parent = unit(acme::sub::inner)`),
    // producing `k_renamed`!
    // W4 blocks `acme::sub::inner` AND its ancestor `acme::sub`, while `acme::clean`
    // stays Whole; `k_renamed` is excluded as a produced key, `k_stay` is kept!
    let r_leave = Rule {
        parent: Parent::Root,
        kind: KeyKind::Function,
        name: ident("new_name"),
        disc: k_renamed.disc,
        to_parent: k_renamed.parent,
        to_name: k_renamed.name.clone(),
    };
    let rules_leave =
        RuleTable::new(vec![relocate_ns(Parent::Root, "legacy", Parent::Root, "acme"), r_leave])
            .unwrap();
    let res_a = run_enum(std::slice::from_ref(&list), &rules_leave, &Amend::default());
    let mut want_a = vec![acme_clean.id(), k_stay.id()];
    want_a.sort();
    assert_eq!(res_a.existing, want_a);
    assert!(!res_a.existing.contains(&k_renamed.id()));
    assert!(!res_a.existing.contains(&acme_sub.id()));
    assert!(!res_a.existing.contains(&acme_sub_inner.id()));

    // Case B: rule arrives in `acme::sub::inner` (`parent = unit(m(acme::sub::inner)) = unit(legacy::sub::inner)`).
    // W4 blocks `acme::sub::inner` AND `acme::sub`, while `acme::clean` stays Whole.
    let r_arrive = Rule {
        parent: Parent::Unit(legacy_sub_inner.id()),
        kind: KeyKind::Function,
        name: ident("arrived"),
        disc: k_arrived.disc,
        to_parent: Parent::Root,
        to_name: ident("from_global"),
    };
    let rules_arrive =
        RuleTable::new(vec![relocate_ns(Parent::Root, "legacy", Parent::Root, "acme"), r_arrive])
            .unwrap();
    let res_b = run_enum(&[list], &rules_arrive, &Amend::default());
    let mut want_b = vec![acme_clean.id(), k_stay.id(), k_renamed.id()];
    want_b.sort();
    assert_eq!(res_b.existing, want_b);
}

/// `unlisted` climbing (both on a moved namespace and through a `plain` parent),
/// plus `unlisted` of a nested namespace preventing its parent from being `whole`,
/// plus `ReviewLine::Unlisted` emission only when the amendment changed the answer.
#[test]
fn wp172_item7_unlisted_climbing_and_review() {
    let acme = ns(Parent::Root, "acme");
    let acme_sub = ns(Parent::Unit(acme.id()), "sub");
    let acme_sub_deep = ns(Parent::Unit(acme_sub.id()), "deep");
    let acme_keep = ns(Parent::Unit(acme.id()), "keep");
    let k_x = fn_key(&acme, "x", 1).id();
    let k_y = fn_key(&acme, "y", 2).id();
    let k_deep = fn_key(&acme_sub_deep, "d", 3).id();
    let k_stay = fn_key(&acme_keep, "k", 4).id();

    let list = make_list(
        "/src/a.cpp",
        vec![
            Space {
                space: acme.clone(),
                opened: true,
                wide: vec![entry(k_x, 1, 1, "acme::x()"), entry(k_y, 2, 1, "acme::y()")],
                local: vec![],
            },
            Space { space: acme_sub.clone(), opened: true, wide: vec![], local: vec![] },
            Space {
                space: acme_sub_deep.clone(),
                opened: true,
                wide: vec![entry(k_deep, 3, 1, "acme::sub::deep::d()")],
                local: vec![],
            },
            Space {
                space: acme_keep.clone(),
                opened: true,
                wide: vec![entry(k_stay, 4, 1, "acme::keep::k()")],
                local: vec![],
            },
        ],
    );

    let rules =
        RuleTable::new(vec![relocate_ns(Parent::Root, "legacy", Parent::Root, "acme")]).unwrap();

    // Unlisting `acme::sub` climbs to `acme::sub::deep` (suppresses `k_deep`),
    // and unlisting `k_x` drops `k_x`; `k_y` and `acme::keep` remain.
    let res = run_enum(
        std::slice::from_ref(&list),
        &rules,
        &Amend { unlisted: &[acme_sub.id(), k_x], ..Amend::default() },
    );
    let mut want = vec![k_y, acme_keep.id()];
    want.sort();
    assert_eq!(res.existing, want);
    assert!(
        res.review
            .contains(&ReviewLine::Unlisted { key: acme_sub.id(), name: "acme::sub".to_owned() })
    );
    assert!(res.review.contains(&ReviewLine::Unlisted { key: k_x, name: "acme::x()".to_owned() }));

    // Unlisting ONLY `acme::sub::deep` must prevent `acme::sub` from becoming Whole!
    let res_nested =
        run_enum(&[list], &rules, &Amend { unlisted: &[acme_sub_deep.id()], ..Amend::default() });
    assert!(!res_nested.existing.contains(&acme_sub.id()));
    assert!(!res_nested.existing.contains(&acme_sub_deep.id()));
    assert!(!res_nested.existing.contains(&k_deep));
    assert!(res_nested.existing.contains(&acme_keep.id()));
}

/// Normal form with `amend.given` and `amend.given_local`:
/// - `given` namespace forces `whole` (even under `members_only`) and drops
///   children (both nested namespaces and entities in `given` / `given_local`);
/// - `given` entity not in any list is kept and reported as `ReviewLine::Given`.
#[test]
fn wp172_item7_given_normal_form() {
    let acme = ns(Parent::Root, "acme");
    let acme_lib = ns(Parent::Unit(acme.id()), "lib");
    let acme_lib_in = ns(Parent::Unit(acme_lib.id()), "in");
    let k_wide = fn_key(&acme_lib_in, "w", 1).id();
    let k_loc = fn_key(&acme_lib_in, "l", 2).id();
    let k_orphan = Digest([0xee; 32]);

    let list = make_list(
        "/src/a.cpp",
        vec![
            Space { space: acme.clone(), opened: true, wide: vec![], local: vec![] },
            Space { space: acme_lib.clone(), opened: false, wide: vec![], local: vec![] },
            Space {
                space: acme_lib_in.clone(),
                opened: true,
                wide: vec![entry(k_wide, 1, 1, "acme::lib::in::w()")],
                local: vec![entry(k_loc, 2, 1, "acme::lib::in::l()")],
            },
        ],
    );
    let rules =
        RuleTable::new(vec![relocate_ns(Parent::Root, "legacy", Parent::Root, "acme")]).unwrap();

    // `acme::lib` is explicitly in `given` (even though `opened: false` and `members_only: true`),
    // along with redundant `acme::lib::in`, `k_wide`, `(k_loc, /src/a.cpp)`, plus `k_orphan`
    // which no list holds.
    let res = run_enum(
        &[list],
        &rules,
        &Amend {
            given: &[acme_lib.id(), acme_lib_in.id(), k_wide, k_orphan],
            given_local: &[ExistingLocal { key: k_loc, file: b"/src/a.cpp".to_vec() }],
            members: &[],
            unlisted: &[],
            unlisted_parents: &[],
            members_only: true,
        },
    );
    let mut want = vec![acme_lib.id(), k_orphan];
    want.sort();
    assert_eq!(res.existing, want);
    assert!(res.existing_local.is_empty());
    assert!(res.review.contains(&ReviewLine::Given {
        key: k_orphan,
        name: String::new(),
        file: None,
    }));
}

/// Multi-observer `v > 1` union (same file with 3 distinct blobs due to macro
/// divergence, plus same wide entity declared in two files, plus same key as
/// wide in one observer and local in another): order-independent across all
/// permutations and split/merge partitions.
#[allow(clippy::too_many_lines, reason = "tests all 6 permutations of a 3-blob v>1 union")]
#[test]
fn wp172_item7_v_gt_1_union_and_order_independence() {
    let acme = ns(Parent::Root, "acme");
    let acme_new = ns(Parent::Unit(acme.id()), "new");
    let k_common = fn_key(&acme, "common", 1).id();
    let k_only_a = fn_key(&acme, "only_a", 2).id();
    let k_only_b = fn_key(&acme, "only_b", 3).id();
    let k_both_classes = fn_key(&acme, "dual", 4).id();
    let k_loc_a = fn_key(&acme, "loc_a", 5).id();
    let k_loc_b = fn_key(&acme, "loc_b", 6).id();
    let k_new_f = fn_key(&acme_new, "f", 7).id();

    // Blob 1 for `/src/h.h`: `#ifdef A` -> only_a, common at line 20, dual as wide, loc_a;
    // `acme::new` not opened here.
    let b1 = make_list(
        "/src/h.h",
        vec![
            Space {
                space: acme.clone(),
                opened: true,
                wide: vec![
                    entry(k_common, 20, 5, "acme::common()"),
                    entry(k_only_a, 10, 5, "acme::only_a()"),
                    entry(k_both_classes, 15, 5, "acme::dual()"),
                ],
                local: vec![entry(k_loc_a, 30, 12, "acme::loc_a()")],
            },
            Space {
                space: acme_new.clone(),
                opened: false,
                wide: vec![entry(k_new_f, 40, 5, "acme::new::f()")],
                local: vec![],
            },
        ],
    );
    // Blob 2 for the SAME file `/src/h.h` (`v = 2`!): `#ifdef B` -> only_b, common at line 12,
    // dual as local, loc_b; `acme::new` IS opened here!
    let b2 = make_list(
        "/src/h.h",
        vec![
            Space {
                space: acme.clone(),
                opened: true,
                wide: vec![
                    entry(k_common, 12, 5, "acme::common()"),
                    entry(k_only_b, 11, 5, "acme::only_b()"),
                ],
                local: vec![
                    entry(k_both_classes, 15, 12, "acme::dual()"),
                    entry(k_loc_b, 35, 12, "acme::loc_b()"),
                ],
            },
            Space {
                space: acme_new.clone(),
                opened: true,
                wide: vec![entry(k_new_f, 40, 5, "acme::new::f()")],
                local: vec![],
            },
        ],
    );
    // Blob 3 for `/src/a.h`: forward declaration of `k_common` at earlier file `/src/a.h`!
    let b3 = make_list(
        "/src/a.h",
        vec![Space {
            space: acme.clone(),
            opened: true,
            wide: vec![entry(k_common, 5, 5, "acme::common()")],
            local: vec![],
        }],
    );

    let rules =
        RuleTable::new(vec![relocate_ns(Parent::Root, "legacy", Parent::Root, "acme")]).unwrap();

    let all = [b1, b2, b3];
    let perms = [[0, 1, 2], [0, 2, 1], [1, 0, 2], [1, 2, 0], [2, 0, 1], [2, 1, 0]];

    let baseline = run_enum(&all, &rules, &Amend::default());
    // Must contain entries from BOTH blob 1 and blob 2 of `/src/h.h`!
    let mut want_existing = vec![k_common, k_only_a, k_only_b, k_both_classes, acme_new.id()];
    want_existing.sort();
    assert_eq!(baseline.existing, want_existing);
    let mut want_local = vec![
        ExistingLocal { key: k_both_classes, file: b"/src/h.h".to_vec() },
        ExistingLocal { key: k_loc_a, file: b"/src/h.h".to_vec() },
        ExistingLocal { key: k_loc_b, file: b"/src/h.h".to_vec() },
    ];
    want_local.sort();
    assert_eq!(baseline.existing_local, want_local);
    // `acme::new` opened in blob 2 only -> Whole, and `k_new_f` counted ONCE (not twice!).
    assert!(baseline.review.contains(&ReviewLine::Whole {
        key: acme_new.id(),
        name: "acme::new".to_owned(),
        spaces: 0,
        entries: 1,
    }));
    // `k_common` picks deterministic least `(file, line, col, name)` -> `/src/a.h:5:5`.
    assert!(baseline.review.contains(&ReviewLine::Entity {
        key: k_common,
        name: "acme::common()".to_owned(),
        file: b"/src/a.h".to_vec(),
        line: 5,
        column: 5,
    }));

    // Every permutation AND split/merge across 3 separate Spaces/Selected gives
    // the exact same result (and duplicates are idempotent!).
    for p in perms {
        let ordered = vec![all[p[0]].clone(), all[p[1]].clone(), all[p[2]].clone()];
        assert_eq!(run_enum(&ordered, &rules, &Amend::default()), baseline, "perm {p:?}");

        let mut merged_sp = Spaces::new();
        for (id, list) in &ordered {
            let mut single = Spaces::new();
            single.add(id, list).unwrap();
            single.add(id, list).unwrap(); // idempotent
            merged_sp.merge(single).unwrap();
        }
        let decided = merged_sp.decide(&rules, &Amend::default()).unwrap();
        let parts: Vec<Selected> = ordered
            .iter()
            .map(|(_, list)| {
                let mut s = Selected::new();
                decided.select(list, &mut s);
                s
            })
            .collect();
        assert_eq!(decided.finish(parts), baseline, "split-merge perm {p:?}");
    }
}

/// Errors of item 7: wrong scheme, missing parent in union, non-namespace space.
#[test]
fn wp172_item7_errors() {
    let acme = ns(Parent::Root, "acme");
    let orphan = ns(Parent::Unit(acme.id()), "sub");
    let rules = RuleTable::empty();

    // 1. Wrong scheme.
    let bad_scheme_id = Digest([0x11; 32]);
    let bad_scheme = OwnedList {
        scheme: SCHEME + 1,
        file: b"/src/a.cpp".to_vec(),
        spaces: vec![Space { space: acme.clone(), opened: true, wide: vec![], local: vec![] }],
    };
    let mut sp = Spaces::new();
    let err = sp.add(&bad_scheme_id, &bad_scheme).unwrap_err();
    assert_eq!(err.list, bad_scheme_id);
    assert!(err.message.contains("scheme"), "{err}");

    // 2. Space whose parent is in no list.
    let orphan_id = Digest([0x22; 32]);
    let orphan_list = OwnedList {
        scheme: SCHEME,
        file: b"/src/a.cpp".to_vec(),
        spaces: vec![Space { space: orphan.clone(), opened: true, wide: vec![], local: vec![] }],
    };
    let mut sp = Spaces::new();
    sp.add(&orphan_id, &orphan_list).unwrap();
    let err = sp.decide(&rules, &Amend::default()).unwrap_err();
    assert_eq!(err.list, orphan_id);
    assert_eq!(err.space, Some(orphan.id()));
    assert!(err.message.contains("parent"), "{err}");

    // 3. Space whose kind is not `namespace`.
    let bad_kind_id = Digest([0x33; 32]);
    let bad_kind = Key { kind: KeyKind::Class, parent: Parent::Root, name: ident("C"), disc: None };
    let bad_kind_list = OwnedList {
        scheme: SCHEME,
        file: b"/src/a.cpp".to_vec(),
        spaces: vec![Space { space: bad_kind.clone(), opened: true, wide: vec![], local: vec![] }],
    };
    let mut sp = Spaces::new();
    let err = sp.add(&bad_kind_id, &bad_kind_list).unwrap_err();
    assert_eq!(err.list, bad_kind_id);
    assert_eq!(err.space, Some(bad_kind.id()));
    assert!(err.message.contains("namespace"), "{err}");
}

/// Deep chain climbing (`Whole -> Covered -> Covered` at depth 3+, plus
/// 3-level `m(n)` / W3 climbing) and strict sort order of `existing`,
/// `existing_local`, and `review` (kills M2 and M15).
#[test]
fn wp172_item7_deep_chain_climbing_and_sorted_outputs() {
    let acme = ns(Parent::Root, "acme");
    let acme_newlib = ns(Parent::Unit(acme.id()), "newlib");
    let acme_mid = ns(Parent::Unit(acme_newlib.id()), "mid");
    let acme_deep = ns(Parent::Unit(acme_mid.id()), "deep");
    let k_deep = fn_key(&acme_deep, "f", 1).id();
    let k_alpha = fn_key(&acme, "alpha", 2).id();
    let k_zeta = fn_key(&acme, "zeta", 3).id();
    let k_loc_a = fn_key(&acme, "la", 4).id();
    let k_loc_z = fn_key(&acme, "lz", 5).id();

    let list = make_list(
        "/src/a.cpp",
        vec![
            Space {
                space: acme.clone(),
                opened: true,
                wide: vec![
                    entry(k_zeta, 1, 1, "acme::zeta()"),
                    entry(k_alpha, 2, 1, "acme::alpha()"),
                ],
                local: vec![entry(k_loc_z, 3, 1, "acme::lz()"), entry(k_loc_a, 4, 1, "acme::la()")],
            },
            Space { space: acme_newlib.clone(), opened: true, wide: vec![], local: vec![] },
            Space { space: acme_mid.clone(), opened: true, wide: vec![], local: vec![] },
            Space {
                space: acme_deep.clone(),
                opened: true,
                wide: vec![entry(k_deep, 5, 1, "acme::newlib::mid::deep::f()")],
                local: vec![],
            },
        ],
    );
    let rules =
        RuleTable::new(vec![relocate_ns(Parent::Root, "legacy", Parent::Root, "acme")]).unwrap();
    let res = run_enum(&[list], &rules, &Amend::default());

    // `acme::newlib` is `Whole`, `mid` and `deep` are both `Covered`: neither
    // `mid`, `deep`, nor `k_deep` may appear in `existing`!
    let mut want_ex = vec![k_alpha, k_zeta, acme_newlib.id()];
    want_ex.sort();
    assert_eq!(res.existing, want_ex);
    assert!(!res.existing.contains(&acme_deep.id()));
    assert!(!res.existing.contains(&k_deep));
    assert!(res.review.contains(&ReviewLine::Whole {
        key: acme_newlib.id(),
        name: "acme::newlib".to_owned(),
        spaces: 2,
        entries: 1,
    }));

    // Strict ascending order on `existing`, `existing_local`, and `review`.
    assert!(res.existing.windows(2).all(|w| w[0] < w[1]), "existing not sorted");
    assert!(res.existing_local.windows(2).all(|w| w[0] < w[1]), "existing_local not sorted");
    let review_keys: Vec<(&str, Digest)> = res
        .review
        .iter()
        .map(|r| match r {
            ReviewLine::Whole { key, name, .. }
            | ReviewLine::Entity { key, name, .. }
            | ReviewLine::Local { key, name, .. }
            | ReviewLine::Unlisted { key, name }
            | ReviewLine::Given { key, name, .. }
            | ReviewLine::Members { key, name, .. }
            | ReviewLine::Opening { key, name, .. } => (name.as_str(), *key),
        })
        .collect();
    assert!(
        review_keys.len() >= 5 && review_keys.windows(2).all(|w| w[0] <= w[1]),
        "review not sorted by (name, key): {review_keys:?}"
    );
    assert_eq!(review_keys[0].0, "acme::alpha()");
    assert_eq!(review_keys.last().unwrap().0, "acme::zeta()");
}

/// WP-172 Stage 2 follow-up (review S3): `unlisted` climbing 3 and 4 levels
/// down (kills reviewer mutant `R-M2`: `unlisted` climbs one level only).
#[test]
fn wp172_followup_unlisted_three_and_four_levels_down() {
    let acme = ns(Parent::Root, "acme");
    let sub = ns(Parent::Unit(acme.id()), "sub");
    let lvl1 = ns(Parent::Unit(sub.id()), "a");
    let lvl2 = ns(Parent::Unit(lvl1.id()), "b");
    let lvl3 = ns(Parent::Unit(lvl2.id()), "c");
    let keep = ns(Parent::Unit(acme.id()), "keep");

    let k_lvl2 = fn_key(&lvl2, "f2", 1).id();
    let k_lvl3_w = fn_key(&lvl3, "f3", 2).id();
    let k_lvl3_l = fn_key(&lvl3, "l3", 3).id();
    let k_keep = fn_key(&keep, "k", 4).id();

    let list = make_list(
        "/src/deep.cpp",
        vec![
            Space { space: acme.clone(), opened: true, wide: vec![], local: vec![] },
            Space { space: sub.clone(), opened: true, wide: vec![], local: vec![] },
            Space { space: lvl1.clone(), opened: true, wide: vec![], local: vec![] },
            Space {
                space: lvl2.clone(),
                opened: true,
                wide: vec![entry(k_lvl2, 1, 1, "acme::sub::a::b::f2()")],
                local: vec![],
            },
            Space {
                space: lvl3.clone(),
                opened: true,
                wide: vec![entry(k_lvl3_w, 2, 1, "acme::sub::a::b::c::f3()")],
                local: vec![entry(k_lvl3_l, 3, 1, "acme::sub::a::b::c::l3()")],
            },
            Space {
                space: keep.clone(),
                opened: true,
                wide: vec![entry(k_keep, 4, 1, "acme::keep::k()")],
                local: vec![],
            },
        ],
    );
    let rules =
        RuleTable::new(vec![relocate_ns(Parent::Root, "legacy", Parent::Root, "acme")]).unwrap();

    // `unlisted acme::sub` must suppress `a`, `a::b` (2 below `sub`), and
    // `a::b::c` (3 below `sub`) in both default and `members_only` modes!
    for members_only in [false, true] {
        let res = run_enum(
            std::slice::from_ref(&list),
            &rules,
            &Amend { unlisted: &[sub.id()], members_only, ..Amend::default() },
        );
        assert!(
            !res.existing.contains(&sub.id())
                && !res.existing.contains(&lvl1.id())
                && !res.existing.contains(&lvl2.id())
                && !res.existing.contains(&lvl3.id())
                && !res.existing.contains(&k_lvl2)
                && !res.existing.contains(&k_lvl3_w),
            "members_only={members_only}: unlisted must climb 3+ levels: {res:?}"
        );
        assert!(res.existing_local.is_empty(), "local 3+ levels down must be omitted: {res:?}");
        if members_only {
            assert_eq!(res.existing, vec![k_keep]);
        } else {
            assert_eq!(res.existing, vec![keep.id()]);
        }
        assert!(
            res.review
                .contains(&ReviewLine::Unlisted { key: sub.id(), name: "acme::sub".to_owned() })
        );
    }
}

/// WP-172 Stage 2 follow-up (review S2 + Bug class 2 adversarial variants):
/// a space whose own key a rule produces, and everything under it (except a
/// descendant that is itself a rule target), is NOT listed.
/// Covers: 2-level chain (H1), 3-level chain (`A -> B -> C -> D`) with wide +
/// local members, produced child inside moved/unmoved parent (sibling still
/// listed), flattening (`llvm::cl -> llvm`, `A::B::C -> A`), expanding
/// (`outer -> outer::inner`, `A -> B::C`), sibling entity-only rule (no
/// over-exclusion), and `v > 1` multi-blob union with chained rules.
#[allow(clippy::too_many_lines, reason = "sweeps every chained/produced-space adversarial variant")]
#[test]
fn wp172_followup_chained_rules_and_produced_spaces() {
    // 1. 3-level chain: A -> B -> C -> D with nested sub-namespaces + wide & local members.
    {
        let ns_alpha = ns(Parent::Root, "A");
        let ns_beta = ns(Parent::Root, "B");
        let beta_sub = ns(Parent::Unit(ns_beta.id()), "sub");
        let beta_anon = anon_ns(Parent::Unit(ns_beta.id()));
        let ns_gamma = ns(Parent::Root, "C");
        let gamma_sub = ns(Parent::Unit(ns_gamma.id()), "sub");
        let ns_delta = ns(Parent::Root, "D");
        let delta_newlib = ns(Parent::Unit(ns_delta.id()), "newlib");

        let beta_fn = fn_key(&ns_beta, "fb", 1).id();
        let beta_nested = fn_key(&beta_sub, "fbs", 2).id();
        let beta_anon_fn = fn_key(&beta_anon, "fbl", 3).id();
        let gamma_fn = fn_key(&ns_gamma, "fc", 4).id();
        let gamma_nested = fn_key(&gamma_sub, "fcs", 5).id();
        let gamma_local = fn_key(&ns_gamma, "fcl", 6).id();
        let delta_fn = fn_key(&ns_delta, "fd", 7).id();
        let delta_newlib_fn = fn_key(&delta_newlib, "fdn", 8).id();

        let list_chain = make_list(
            "/src/chain.cpp",
            vec![
                Space { space: ns_alpha.clone(), opened: true, wide: vec![], local: vec![] },
                Space {
                    space: ns_beta.clone(),
                    opened: true,
                    wide: vec![entry(beta_fn, 1, 1, "B::fb()")],
                    local: vec![],
                },
                Space {
                    space: beta_sub.clone(),
                    opened: true,
                    wide: vec![entry(beta_nested, 2, 1, "B::sub::fbs()")],
                    local: vec![],
                },
                Space {
                    space: beta_anon.clone(),
                    opened: true,
                    wide: vec![],
                    local: vec![entry(beta_anon_fn, 3, 1, "B::(anonymous)::fbl()")],
                },
                Space {
                    space: ns_gamma.clone(),
                    opened: true,
                    wide: vec![entry(gamma_fn, 4, 1, "C::fc()")],
                    local: vec![entry(gamma_local, 5, 1, "C::fcl()")],
                },
                Space {
                    space: gamma_sub.clone(),
                    opened: true,
                    wide: vec![entry(gamma_nested, 6, 1, "C::sub::fcs()")],
                    local: vec![],
                },
                Space {
                    space: ns_delta.clone(),
                    opened: true,
                    wide: vec![entry(delta_fn, 7, 1, "D::fd()")],
                    local: vec![],
                },
                Space {
                    space: delta_newlib.clone(),
                    opened: true,
                    wide: vec![entry(delta_newlib_fn, 8, 1, "D::newlib::fdn()")],
                    local: vec![],
                },
            ],
        );
        let rules_3 = RuleTable::new(vec![
            relocate_ns(Parent::Root, "A", Parent::Root, "B"),
            relocate_ns(Parent::Root, "B", Parent::Root, "C"),
            relocate_ns(Parent::Root, "C", Parent::Root, "D"),
        ])
        .unwrap();
        let res_3 = run_enum(&[list_chain], &rules_3, &Amend::default());
        // A, B, C (and all sub-namespaces / wide & local members under them) are
        // produced spaces -> NOT listed. Only D::fd() and whole D::newlib remain!
        let mut want_3 = vec![delta_fn, delta_newlib.id()];
        want_3.sort();
        assert_eq!(res_3.existing, want_3);
        assert!(res_3.existing_local.is_empty());
    }

    // 2. Produced child space nested inside a moved parent:
    // `relocate X => :: P`, `relocate P::gone => :: Q`.
    // Sibling `P::keep` MUST STILL be listed whole; `P::gone` & `P::gone::deep` NOT listed!
    {
        let ns_parent = ns(Parent::Root, "P");
        let p_keep = ns(Parent::Unit(ns_parent.id()), "keep");
        let p_gone = ns(Parent::Unit(ns_parent.id()), "gone");
        let p_gone_deep = ns(Parent::Unit(p_gone.id()), "deep");
        let parent_fn = fn_key(&ns_parent, "fp", 10).id();
        let sibling_keep_fn = fn_key(&p_keep, "fk", 11).id();
        let gone_fn = fn_key(&p_gone, "fg", 12).id();
        let gone_deep_loc = fn_key(&p_gone_deep, "fgl", 13).id();

        let list_child = make_list(
            "/src/child.cpp",
            vec![
                Space {
                    space: ns_parent.clone(),
                    opened: true,
                    wide: vec![entry(parent_fn, 1, 1, "P::fp()")],
                    local: vec![],
                },
                Space {
                    space: p_keep.clone(),
                    opened: true,
                    wide: vec![entry(sibling_keep_fn, 2, 1, "P::keep::fk()")],
                    local: vec![],
                },
                Space {
                    space: p_gone.clone(),
                    opened: true,
                    wide: vec![entry(gone_fn, 3, 1, "P::gone::fg()")],
                    local: vec![],
                },
                Space {
                    space: p_gone_deep.clone(),
                    opened: true,
                    wide: vec![],
                    local: vec![entry(gone_deep_loc, 4, 1, "P::gone::deep::fgl()")],
                },
            ],
        );
        let rules_child = RuleTable::new(vec![
            relocate_ns(Parent::Root, "X", Parent::Root, "P"),
            relocate_ns(Parent::Unit(ns_parent.id()), "gone", Parent::Root, "Q"),
        ])
        .unwrap();
        let res_child = run_enum(&[list_child], &rules_child, &Amend::default());
        let mut want_child = vec![parent_fn, p_keep.id()];
        want_child.sort();
        assert_eq!(res_child.existing, want_child);
        assert!(res_child.existing_local.is_empty());
    }

    // 3. Flattening (`llvm::cl -> llvm`, I1) and multi-level flattening (`llvm::a::b -> llvm`):
    // source namespace `llvm::cl` and its children are NOT listed (not even whole);
    // `llvm::x()` and unrelated sibling `llvm::other` ARE listed.
    let llvm = ns(Parent::Root, "llvm");
    let llvm_cl = ns(Parent::Unit(llvm.id()), "cl");
    let llvm_cl_detail = ns(Parent::Unit(llvm_cl.id()), "detail");
    let llvm_other = ns(Parent::Unit(llvm.id()), "other");
    let key_llvm_x = fn_key(&llvm, "x", 20).id();
    let key_cl_y = fn_key(&llvm_cl, "y", 21).id();
    let key_cl_detail_w = fn_key(&llvm_cl_detail, "w", 22).id();
    let key_llvm_other = fn_key(&llvm_other, "o", 23).id();

    let list_flat = make_list(
        "/src/flat.cpp",
        vec![
            Space {
                space: llvm.clone(),
                opened: true,
                wide: vec![entry(key_llvm_x, 1, 1, "llvm::x()")],
                local: vec![],
            },
            Space {
                space: llvm_cl.clone(),
                opened: true,
                wide: vec![entry(key_cl_y, 2, 1, "llvm::cl::y()")],
                local: vec![],
            },
            Space {
                space: llvm_cl_detail.clone(),
                opened: true,
                wide: vec![entry(key_cl_detail_w, 3, 1, "llvm::cl::detail::w()")],
                local: vec![],
            },
            Space {
                space: llvm_other.clone(),
                opened: true,
                wide: vec![entry(key_llvm_other, 4, 1, "llvm::other::o()")],
                local: vec![],
            },
        ],
    );
    let rules_flat =
        RuleTable::new(vec![relocate_ns(Parent::Unit(llvm.id()), "cl", Parent::Root, "llvm")])
            .unwrap();
    let res_flat = run_enum(&[list_flat], &rules_flat, &Amend::default());
    let mut want_flat = vec![key_llvm_x, llvm_other.id()];
    want_flat.sort();
    assert_eq!(res_flat.existing, want_flat);
    assert!(!res_flat.existing.contains(&llvm_cl.id()));
    assert!(!res_flat.existing.contains(&key_cl_y));
    assert!(!res_flat.existing.contains(&key_cl_detail_w));

    // 4. Expanding into child (`relocate outer => outer :: inner`) and into
    // another root (`relocate src => dst :: sub`):
    // `outer` is produced (not listed), `outer::sub` inherits produced (not listed),
    // while `outer::inner` IS the rule's target (`matched`) so `outer::inner::keep()`
    // and `whole outer::inner::deep` MUST STILL be listed!
    let outer = ns(Parent::Root, "outer");
    let outer_sub = ns(Parent::Unit(outer.id()), "sub");
    let outer_inner = ns(Parent::Unit(outer.id()), "inner");
    let outer_inner_deep = ns(Parent::Unit(outer_inner.id()), "deep");
    let key_outer = fn_key(&outer, "fo", 30).id();
    let key_outer_sub = fn_key(&outer_sub, "fos", 31).id();
    let key_kept_member = fn_key(&outer_inner, "keep", 32).id();
    let key_nested_leaf = fn_key(&outer_inner_deep, "kd", 33).id();

    let list_exp = make_list(
        "/src/exp.cpp",
        vec![
            Space {
                space: outer.clone(),
                opened: true,
                wide: vec![entry(key_outer, 1, 1, "outer::fo()")],
                local: vec![],
            },
            Space {
                space: outer_sub.clone(),
                opened: true,
                wide: vec![entry(key_outer_sub, 2, 1, "outer::sub::fos()")],
                local: vec![],
            },
            Space {
                space: outer_inner.clone(),
                opened: true,
                wide: vec![entry(key_kept_member, 3, 1, "outer::inner::keep()")],
                local: vec![],
            },
            Space {
                space: outer_inner_deep.clone(),
                opened: true,
                wide: vec![entry(key_nested_leaf, 4, 1, "outer::inner::deep::kd()")],
                local: vec![],
            },
        ],
    );
    let rules_exp =
        RuleTable::new(vec![relocate_ns(Parent::Root, "outer", Parent::Unit(outer.id()), "inner")])
            .unwrap();
    let res_exp = run_enum(&[list_exp], &rules_exp, &Amend::default());
    let mut want_exp = vec![key_kept_member, outer_inner_deep.id()];
    want_exp.sort();
    assert_eq!(res_exp.existing, want_exp);

    // 5. Sibling rule moving ONLY an entity (not a space) out of / into an
    // existing namespace MUST NOT exclude the namespace itself (no over-exclusion)!
    let acme = ns(Parent::Root, "acme");
    let acme_keep = fn_key(&acme, "stay", 40);
    let acme_moved = fn_key(&acme, "moved_fn", 41);
    let list_ent = make_list(
        "/src/ent.cpp",
        vec![Space {
            space: acme.clone(),
            opened: true,
            wide: vec![
                entry(acme_keep.id(), 1, 1, "acme::stay()"),
                entry(acme_moved.id(), 2, 1, "acme::moved_fn()"),
            ],
            local: vec![],
        }],
    );
    let r_ent = Rule {
        parent: Parent::Root,
        kind: KeyKind::Function,
        name: ident("top_fn"),
        disc: acme_moved.disc,
        to_parent: acme_moved.parent,
        to_name: acme_moved.name.clone(),
    };
    let rules_ent =
        RuleTable::new(vec![relocate_ns(Parent::Root, "legacy", Parent::Root, "acme"), r_ent])
            .unwrap();
    let res_ent = run_enum(&[list_ent], &rules_ent, &Amend::default());
    assert_eq!(res_ent.existing, vec![acme_keep.id()]);

    // 6. Multi-observer `v > 1` union with chained rules: two distinct blobs for
    // the same header `/src/h.h` under `legacy -> acme -> modern` must exclude
    // `acme` from BOTH blobs and union `modern` from BOTH blobs order-independently.
    let modern = ns(Parent::Root, "modern");
    let key_modern_first = fn_key(&modern, "ma", 50).id();
    let key_modern_second = fn_key(&modern, "mb", 51).id();
    let key_acme_first = fn_key(&acme, "aa", 52).id();
    let key_acme_second = fn_key(&acme, "ab", 53).id();
    let hb1 = make_list(
        "/src/h.h",
        vec![
            Space {
                space: acme.clone(),
                opened: true,
                wide: vec![entry(key_acme_first, 1, 1, "acme::aa()")],
                local: vec![],
            },
            Space {
                space: modern.clone(),
                opened: true,
                wide: vec![entry(key_modern_first, 2, 1, "modern::ma()")],
                local: vec![],
            },
        ],
    );
    let hb2 = make_list(
        "/src/h.h",
        vec![
            Space {
                space: acme.clone(),
                opened: true,
                wide: vec![entry(key_acme_second, 1, 1, "acme::ab()")],
                local: vec![],
            },
            Space {
                space: modern.clone(),
                opened: true,
                wide: vec![entry(key_modern_second, 2, 1, "modern::mb()")],
                local: vec![],
            },
        ],
    );
    let rules_h1 = RuleTable::new(vec![
        relocate_ns(Parent::Root, "legacy", Parent::Root, "acme"),
        relocate_ns(Parent::Root, "acme", Parent::Root, "modern"),
    ])
    .unwrap();
    let res_v1 = run_enum(&[hb1.clone(), hb2.clone()], &rules_h1, &Amend::default());
    let res_v2 = run_enum(&[hb2, hb1], &rules_h1, &Amend::default());
    let mut want_v = vec![key_modern_first, key_modern_second];
    want_v.sort();
    assert_eq!(res_v1, res_v2);
    assert_eq!(res_v1.existing, want_v);
}

/// WP-172 Stage 2 follow-up (review S1): `Spaces::decide` refuses `unlisted`
/// and `members` on or beneath a hand-written whole `given` space (F4 & deep F4),
/// while allowing a hand-written `given` override inside an `unlisted` ancestor.
#[test]
fn wp172_followup_silent_amendments_refused_in_decide() {
    let acme = ns(Parent::Root, "acme");
    let newlib = ns(Parent::Unit(acme.id()), "newlib");
    let inner = ns(Parent::Unit(newlib.id()), "inner");
    let deep = ns(Parent::Unit(inner.id()), "deep");
    let other = ns(Parent::Unit(newlib.id()), "other");

    let k_deep = fn_key(&deep, "z", 1).id();
    let k_other = fn_key(&other, "o", 2).id();
    let list = make_list(
        "/src/f4.cpp",
        vec![
            Space { space: acme.clone(), opened: true, wide: vec![], local: vec![] },
            Space { space: newlib.clone(), opened: true, wide: vec![], local: vec![] },
            Space { space: inner.clone(), opened: true, wide: vec![], local: vec![] },
            Space {
                space: deep.clone(),
                opened: true,
                wide: vec![entry(k_deep, 1, 1, "acme::newlib::inner::deep::z()")],
                local: vec![],
            },
            Space {
                space: other.clone(),
                opened: true,
                wide: vec![entry(k_other, 2, 1, "acme::newlib::other::o()")],
                local: vec![],
            },
        ],
    );
    let rules =
        RuleTable::new(vec![relocate_ns(Parent::Root, "legacy", Parent::Root, "acme")]).unwrap();

    // F4: direct, 1-level child, and 2-level deep child `unlisted` under `given` whole -> Err!
    for bad_unlisted in [newlib.id(), inner.id(), deep.id()] {
        let mut sp = Spaces::new();
        sp.add(&list.0, &list.1).unwrap();
        let err = sp
            .decide(
                &rules,
                &Amend { given: &[newlib.id()], unlisted: &[bad_unlisted], ..Amend::default() },
            )
            .unwrap_err();
        assert!(err.message.contains("unlisted") && err.message.contains("acme::newlib"), "{err}");
    }

    // `members` on or under `given` whole (depths 0, 1, and 2) -> Err!
    for bad_members in [newlib.id(), inner.id(), deep.id()] {
        let mut sp = Spaces::new();
        sp.add(&list.0, &list.1).unwrap();
        let err = sp
            .decide(
                &rules,
                &Amend { given: &[newlib.id()], members: &[bad_members], ..Amend::default() },
            )
            .unwrap_err();
        assert!(err.message.contains("members") && err.message.contains("acme::newlib"), "{err}");
    }

    // Valid non-conflicting direction: `unlisted acme::newlib` + `given acme::newlib::inner`
    // keeps `acme::newlib::inner` whole while omitting `acme::newlib::other`.
    let ok = run_enum(
        &[list],
        &rules,
        &Amend { given: &[inner.id()], unlisted: &[newlib.id()], ..Amend::default() },
    );
    assert_eq!(ok.existing, vec![inner.id()]);
}

/// The `members` review lines of `res`, as `(name, entries)`.
fn members_lines(res: &Enumerated) -> Vec<(String, u64)> {
    res.review
        .iter()
        .filter_map(|r| match r {
            ReviewLine::Members { name, entries, .. } => Some((name.clone(), *entries)),
            _ => None,
        })
        .collect()
}

/// WP-172 Stage 2 follow-ups round 2 (S2): an explicit `members` line on a
/// produced space overrides `produced` for that space alone, and is reported
/// (`ReviewLine::Members`, with the entries it gave); the parents of
/// `unlisted` entities never override; no `members` on or beneath a produced
/// space is silently ignored.
#[allow(clippy::too_many_lines, reason = "sweeps the override's variants")]
#[test]
fn wp172_round2_members_overrides_produced() {
    // P1: `relocate legacy => :: acme`, `relocate acme => :: modern`;
    // pre `legacy::g`, `acme::{y,z}`, `acme::sub::w`.
    let legacy = ns(Parent::Root, "legacy");
    let acme = ns(Parent::Root, "acme");
    let acme_sub = ns(Parent::Unit(acme.id()), "sub");
    let acme_inl = ns(Parent::Unit(acme.id()), "v1");
    let acme_anon = anon_ns(Parent::Unit(acme.id()));
    let k_g = fn_key(&legacy, "g", 1).id();
    let k_y = fn_key(&acme, "y", 2).id();
    let k_z = fn_key(&acme, "z", 3).id();
    let k_w = fn_key(&acme_sub, "w", 4).id();
    let k_v = fn_key(&acme_inl, "v", 5).id();
    let k_s = fn_key(&acme_anon, "s", 6).id();
    let list = make_list(
        "/src/p1.cpp",
        vec![
            Space {
                space: legacy.clone(),
                opened: true,
                wide: vec![entry(k_g, 1, 1, "legacy::g()")],
                local: vec![],
            },
            Space {
                space: acme.clone(),
                opened: true,
                wide: vec![entry(k_y, 2, 1, "acme::y()"), entry(k_z, 3, 1, "acme::z()")],
                local: vec![],
            },
            Space {
                space: acme_sub.clone(),
                opened: true,
                wide: vec![entry(k_w, 4, 1, "acme::sub::w()")],
                local: vec![],
            },
            Space {
                space: acme_inl.clone(),
                opened: true,
                wide: vec![entry(k_v, 5, 1, "acme::v1::v()")],
                local: vec![],
            },
            Space {
                space: acme_anon.clone(),
                opened: true,
                wide: vec![],
                local: vec![entry(k_s, 6, 1, "acme::(anonymous)::s()")],
            },
        ],
    );
    let rules = RuleTable::new(vec![
        relocate_ns(Parent::Root, "legacy", Parent::Root, "acme"),
        relocate_ns(Parent::Root, "acme", Parent::Root, "modern"),
    ])
    .unwrap();
    let sorted = |mut v: Vec<Digest>| {
        v.sort();
        v
    };

    // Default: `acme` and all beneath it is produced; nothing listed, no line.
    let res = run_enum(std::slice::from_ref(&list), &rules, &Amend::default());
    assert!(res.existing.is_empty() && res.existing_local.is_empty(), "{res:?}");
    assert!(members_lines(&res).is_empty());

    // P1 + `members acme`: acme's own members are listed (not those of the
    // spaces beneath it, which stay produced), and the override is said.
    let res = run_enum(
        std::slice::from_ref(&list),
        &rules,
        &Amend { members: &[acme.id()], ..Amend::default() },
    );
    assert_eq!(res.existing, sorted(vec![k_y, k_z]));
    assert!(res.existing_local.is_empty());
    assert_eq!(members_lines(&res), [("acme".to_owned(), 2)]);

    // P1 + `members acme` + `unlisted acme::z()`: only the staying y.
    let res = run_enum(
        std::slice::from_ref(&list),
        &rules,
        &Amend {
            members: &[acme.id()],
            unlisted: &[k_z],
            unlisted_parents: &[acme.id()],
            ..Amend::default()
        },
    );
    assert_eq!(res.existing, vec![k_y]);
    assert_eq!(members_lines(&res), [("acme".to_owned(), 1)]);
    assert!(
        res.review.iter().any(|r| matches!(r, ReviewLine::Unlisted { key, .. } if *key == k_z))
    );

    // `unlisted acme::z()` alone: its parent never overrides `produced`.
    let res = run_enum(
        std::slice::from_ref(&list),
        &rules,
        &Amend { unlisted: &[k_z], unlisted_parents: &[acme.id()], ..Amend::default() },
    );
    assert!(res.existing.is_empty(), "{res:?}");
    assert!(members_lines(&res).is_empty());

    // Beneath a produced space: `members acme::sub` lists `acme::sub::w()`
    // only; `acme` itself stays produced.
    let res = run_enum(
        std::slice::from_ref(&list),
        &rules,
        &Amend { members: &[acme_sub.id()], ..Amend::default() },
    );
    assert_eq!(res.existing, vec![k_w]);
    assert_eq!(members_lines(&res), [("acme::sub".to_owned(), 1)]);

    // Both, in either order of the `members` list: one answer.
    let both_ab = run_enum(
        std::slice::from_ref(&list),
        &rules,
        &Amend { members: &[acme.id(), acme_sub.id()], ..Amend::default() },
    );
    let both_ba = run_enum(
        std::slice::from_ref(&list),
        &rules,
        &Amend { members: &[acme_sub.id(), acme.id()], ..Amend::default() },
    );
    assert_eq!(both_ab, both_ba);
    assert_eq!(both_ab.existing, sorted(vec![k_y, k_z, k_w]));
    assert_eq!(members_lines(&both_ab), [("acme".to_owned(), 2), ("acme::sub".to_owned(), 1)]);

    // An inline namespace and an unnamed namespace under a produced space.
    let res = run_enum(
        std::slice::from_ref(&list),
        &rules,
        &Amend { members: &[acme_inl.id(), acme_anon.id()], ..Amend::default() },
    );
    assert_eq!(res.existing, vec![k_v]);
    assert_eq!(res.existing_local, vec![ExistingLocal { key: k_s, file: b"/src/p1.cpp".to_vec() }]);
    assert_eq!(
        members_lines(&res),
        [("acme::(anonymous namespace)".to_owned(), 1), ("acme::v1".to_owned(), 1)]
    );

    // `members` with `--members-only`: the same.
    let res = run_enum(
        std::slice::from_ref(&list),
        &rules,
        &Amend { members: &[acme.id()], members_only: true, ..Amend::default() },
    );
    assert_eq!(res.existing, sorted(vec![k_y, k_z]));
    assert_eq!(members_lines(&res), [("acme".to_owned(), 2)]);

    // A produced space no rule moves (`legacy`, the chain's first source):
    // nothing to list, and the line still says so (0 entries).
    let res = run_enum(
        std::slice::from_ref(&list),
        &rules,
        &Amend { members: &[legacy.id()], ..Amend::default() },
    );
    assert!(res.existing.is_empty(), "{res:?}");
    assert_eq!(members_lines(&res), [("legacy".to_owned(), 0)]);

    // Under an `unlisted` produced ancestor: nothing listed, line with 0.
    let res = run_enum(
        std::slice::from_ref(&list),
        &rules,
        &Amend { members: &[acme_sub.id()], unlisted: &[acme.id()], ..Amend::default() },
    );
    assert!(res.existing.is_empty(), "{res:?}");
    assert_eq!(members_lines(&res), [("acme::sub".to_owned(), 0)]);

    // A produced entity key under the overridden space is still not listed
    // (limit 1): `relocate acme::z() => :: zz` produces `acme::z()`.
    let z_key = fn_key(&acme, "z", 3);
    let r_z = Rule {
        parent: Parent::Root,
        kind: KeyKind::Function,
        name: ident("zz"),
        disc: z_key.disc,
        to_parent: z_key.parent,
        to_name: z_key.name.clone(),
    };
    let rules_z = RuleTable::new(vec![
        relocate_ns(Parent::Root, "legacy", Parent::Root, "acme"),
        relocate_ns(Parent::Root, "acme", Parent::Root, "modern"),
        r_z,
    ])
    .unwrap();
    let res = run_enum(
        std::slice::from_ref(&list),
        &rules_z,
        &Amend { members: &[acme.id()], ..Amend::default() },
    );
    assert_eq!(res.existing, vec![k_y]);
    assert_eq!(members_lines(&res), [("acme".to_owned(), 1)]);

    // `members` on a space outside any produced scope: no override line.
    let modern = ns(Parent::Root, "modern");
    let k_m = fn_key(&modern, "m", 7).id();
    let list_m = make_list(
        "/src/m.cpp",
        vec![Space {
            space: modern.clone(),
            opened: true,
            wide: vec![entry(k_m, 1, 1, "modern::m()")],
            local: vec![],
        }],
    );
    let res = run_enum(&[list_m], &rules, &Amend { members: &[modern.id()], ..Amend::default() });
    assert_eq!(res.existing, vec![k_m]);
    assert!(members_lines(&res).is_empty());

    // Multi-part parallel `Selected::merge` with duplicate wide key and
    // per-file local keys: counts deduplicate wide keys and distinguish files.
    let k_loc = fn_key(&acme, "loc", 8).id();
    let l_a = make_list(
        "/src/a.cpp",
        vec![Space {
            space: acme.clone(),
            opened: true,
            wide: vec![entry(k_y, 1, 1, "acme::y()")],
            local: vec![entry(k_loc, 2, 1, "acme::loc()")],
        }],
    );
    let l_b = make_list(
        "/src/b.cpp",
        vec![Space {
            space: acme.clone(),
            opened: true,
            wide: vec![entry(k_y, 1, 1, "acme::y()"), entry(k_z, 3, 1, "acme::z()")],
            local: vec![entry(k_loc, 2, 1, "acme::loc()")],
        }],
    );
    let mut sp2 = Spaces::new();
    sp2.add(&l_a.0, &l_a.1).unwrap();
    sp2.add(&l_b.0, &l_b.1).unwrap();
    let dec2 = sp2.decide(&rules, &Amend { members: &[acme.id()], ..Amend::default() }).unwrap();
    let (mut p_a, mut p_b) = (Selected::new(), Selected::new());
    dec2.select(&l_a.1, &mut p_a);
    dec2.select(&l_b.1, &mut p_b);
    let r_ab = dec2.clone().finish(vec![p_a.clone(), p_b.clone()]);
    let r_ba = dec2.finish(vec![p_b, p_a]);
    assert_eq!(r_ab, r_ba);
    // 2 wide (`y`, `z`) + 2 local (`loc` in a.cpp and b.cpp) = 4 entries.
    assert_eq!(members_lines(&r_ab), [("acme".to_owned(), 4)]);
}

/// WP-172 Stage 2 follow-ups round 2 (S2, partial flatten FL2p): `relocate
/// llvm::cl => :: llvm` produces `llvm::cl`; `members llvm::cl` lists its own
/// members (the staying ones are then right, the moving ones `unlisted`),
/// while `llvm::cl::detail` stays produced.
#[test]
fn wp172_round2_members_on_partial_flatten() {
    let llvm = ns(Parent::Root, "llvm");
    let cl = ns(Parent::Unit(llvm.id()), "cl");
    let detail = ns(Parent::Unit(cl.id()), "detail");
    let k_x = fn_key(&llvm, "x", 1).id();
    let k_y = fn_key(&cl, "y", 2).id();
    let k_z = fn_key(&cl, "z", 3).id();
    let k_d = fn_key(&detail, "d", 4).id();
    let list = make_list(
        "/src/fl.cpp",
        vec![
            Space {
                space: llvm.clone(),
                opened: true,
                wide: vec![entry(k_x, 1, 1, "llvm::x()")],
                local: vec![],
            },
            Space {
                space: cl.clone(),
                opened: true,
                wide: vec![entry(k_y, 2, 1, "llvm::cl::y()"), entry(k_z, 3, 1, "llvm::cl::z()")],
                local: vec![],
            },
            Space {
                space: detail.clone(),
                opened: true,
                wide: vec![entry(k_d, 4, 1, "llvm::cl::detail::d()")],
                local: vec![],
            },
        ],
    );
    let rules =
        RuleTable::new(vec![relocate_ns(Parent::Unit(llvm.id()), "cl", Parent::Root, "llvm")])
            .unwrap();
    let res = run_enum(std::slice::from_ref(&list), &rules, &Amend::default());
    assert_eq!(res.existing, vec![k_x]);
    assert!(members_lines(&res).is_empty());

    let res = run_enum(
        std::slice::from_ref(&list),
        &rules,
        &Amend {
            members: &[cl.id()],
            unlisted: &[k_y],
            unlisted_parents: &[cl.id()],
            ..Amend::default()
        },
    );
    let mut want = vec![k_x, k_z];
    want.sort();
    assert_eq!(res.existing, want);
    assert_eq!(members_lines(&res), [("llvm::cl".to_owned(), 1)]);
}

/// WP-172 Stage 2 follow-ups round 2 (S3): the reset. A space beneath a
/// produced space that is itself a rule's target (`matched`, and not itself
/// produced) is out of the produced scope: its members are listed as any
/// target's are, and a `members` line on it is no override.
#[test]
fn wp172_round2_reset_at_matched_descendant() {
    // R3c: `relocate legacy => :: acme`, `relocate acme => :: modern`,
    // `relocate legacy2 => acme :: sub`: `acme` is produced, `acme::sub` is
    // the third rule's target (m(acme::sub) = legacy2).
    let acme = ns(Parent::Root, "acme");
    let sub = ns(Parent::Unit(acme.id()), "sub");
    let sub_deep = ns(Parent::Unit(sub.id()), "deep");
    let k_k = fn_key(&acme, "k", 1).id();
    let k_y = fn_key(&sub, "y", 2).id();
    let k_d = fn_key(&sub_deep, "d", 3).id();
    let list = make_list(
        "/src/r3c.cpp",
        vec![
            Space {
                space: acme.clone(),
                opened: true,
                wide: vec![entry(k_k, 1, 1, "acme::k()")],
                local: vec![],
            },
            Space {
                space: sub.clone(),
                opened: true,
                wide: vec![entry(k_y, 2, 1, "acme::sub::y()")],
                local: vec![],
            },
            Space {
                space: sub_deep.clone(),
                opened: true,
                wide: vec![entry(k_d, 3, 1, "acme::sub::deep::d()")],
                local: vec![],
            },
        ],
    );
    let legacy = ns(Parent::Root, "legacy");
    let rules = RuleTable::new(vec![
        relocate_ns(Parent::Root, "legacy", Parent::Root, "acme"),
        relocate_ns(Parent::Root, "acme", Parent::Root, "modern"),
        // The target parent is written mapped: m(acme) = legacy.
        relocate_ns(Parent::Root, "legacy2", Parent::Unit(legacy.id()), "sub"),
    ])
    .unwrap();
    let res = run_enum(std::slice::from_ref(&list), &rules, &Amend::default());
    // acme::k() is produced (not listed); acme::sub is reset (its member y
    // is listed, and acme::sub::deep, a born-new space under it, whole).
    let mut want = vec![k_y, sub_deep.id()];
    want.sort();
    assert_eq!(res.existing, want);
    assert!(members_lines(&res).is_empty());

    // `members acme::sub` on the reset descendant: honoured as for any
    // target, no override line.
    let res = run_enum(
        std::slice::from_ref(&list),
        &rules,
        &Amend { members: &[sub.id()], ..Amend::default() },
    );
    assert_eq!(res.existing, want);
    assert!(members_lines(&res).is_empty());

    // `members acme::sub::deep` beneath it: expands deep to its members.
    let res = run_enum(
        std::slice::from_ref(&list),
        &rules,
        &Amend { members: &[sub_deep.id()], ..Amend::default() },
    );
    let mut want_deep = vec![k_y, k_d];
    want_deep.sort();
    assert_eq!(res.existing, want_deep);
    assert!(members_lines(&res).is_empty());
}

/// WP-172 Stage 2 follow-ups rounds 2 & 3 (SF2): `Spaces::decide` refuses F3
/// itself at depth 0, 1, 2, and 3 below a hand-written whole `given` space
/// (killing Q1b: `parent_covered` narrowed to `State::Whole`), while still
/// allowing an `unlisted` entity in a sibling space outside the `given` space.
#[test]
fn wp172_round2_f3_refused_in_decide() {
    let acme = ns(Parent::Root, "acme");
    let newlib = ns(Parent::Unit(acme.id()), "newlib");
    let inner = ns(Parent::Unit(newlib.id()), "inner");
    let deep = ns(Parent::Unit(inner.id()), "deep");
    let deeper = ns(Parent::Unit(deep.id()), "deeper");
    let sib = ns(Parent::Unit(acme.id()), "sib");
    let k_q = fn_key(&newlib, "q", 1).id();
    let k_i = fn_key(&inner, "i", 2).id();
    let k_d = fn_key(&deep, "d", 3).id();
    let k_e = fn_key(&deeper, "e", 4).id();
    let k_s = fn_key(&sib, "s", 5).id();
    let k_s_keep = fn_key(&sib, "sk", 6).id();
    let list = make_list(
        "/src/f3.cpp",
        vec![
            Space { space: acme.clone(), opened: true, wide: vec![], local: vec![] },
            Space {
                space: newlib.clone(),
                opened: true,
                wide: vec![entry(k_q, 1, 1, "acme::newlib::q()")],
                local: vec![],
            },
            Space {
                space: inner.clone(),
                opened: true,
                wide: vec![entry(k_i, 2, 1, "acme::newlib::inner::i()")],
                local: vec![],
            },
            Space {
                space: deep.clone(),
                opened: true,
                wide: vec![entry(k_d, 3, 1, "acme::newlib::inner::deep::d()")],
                local: vec![],
            },
            Space {
                space: deeper.clone(),
                opened: true,
                wide: vec![entry(k_e, 4, 1, "acme::newlib::inner::deep::deeper::e()")],
                local: vec![],
            },
            Space {
                space: sib.clone(),
                opened: true,
                wide: vec![
                    entry(k_s, 5, 1, "acme::sib::s()"),
                    entry(k_s_keep, 6, 1, "acme::sib::sk()"),
                ],
                local: vec![],
            },
        ],
    );
    let rules =
        RuleTable::new(vec![relocate_ns(Parent::Root, "legacy", Parent::Root, "acme")]).unwrap();
    // Depth 0 (`newlib`), depth 1 (`inner`), depth 2 (`deep`, kills Q1b), and
    // depth 3 (`deeper`): every one is refused and names `acme::newlib`.
    for (unlisted, parent) in
        [(k_q, newlib.id()), (k_i, inner.id()), (k_d, deep.id()), (k_e, deeper.id())]
    {
        let mut sp = Spaces::new();
        sp.add(&list.0, &list.1).unwrap();
        let err = sp
            .decide(
                &rules,
                &Amend {
                    given: &[newlib.id()],
                    unlisted: &[unlisted],
                    unlisted_parents: &[parent],
                    ..Amend::default()
                },
            )
            .unwrap_err();
        assert!(
            err.message.contains("`unlisted` entity") && err.message.contains("acme::newlib"),
            "{err}"
        );
    }

    // Sibling space outside `given` whole `acme::newlib`: `unlisted acme::sib::s()`
    // succeeds, keeps `acme::newlib` whole, and enumerates `acme::sib::sk()` only.
    let res = run_enum(
        &[list],
        &rules,
        &Amend {
            given: &[newlib.id()],
            unlisted: &[k_s],
            unlisted_parents: &[sib.id()],
            ..Amend::default()
        },
    );
    let mut want = vec![newlib.id(), k_s_keep];
    want.sort();
    assert_eq!(res.existing, want);
}

/// WP-172 Stage 2 follow-ups round 4 (N2): a moved space in a produced
/// space's scope overridden by an explicit `members` line prints `0` entries
/// when all of its direct members are `unlisted`, all are produced, a mix of
/// produced and `unlisted` leaves none, or it has no direct members.
#[allow(clippy::too_many_lines, reason = "exercises all moved-overridden 0-entry N2 shapes")]
#[test]
fn wp172_round4_n2_moved_overridden_zero_entries() {
    let members_lines = |res: &Enumerated| -> Vec<(String, u64)> {
        res.review
            .iter()
            .filter_map(|r| match r {
                ReviewLine::Members { name, entries, .. } => Some((name.clone(), *entries)),
                _ => None,
            })
            .collect()
    };

    let legacy = ns(Parent::Root, "legacy");
    let acme = ns(Parent::Root, "acme");
    let acme_empty = ns(Parent::Unit(acme.id()), "empty_sub");
    let acme_empty_child = ns(Parent::Unit(acme_empty.id()), "child");

    let k_g = fn_key(&legacy, "g", 1).id();
    let y_key = fn_key(&acme, "y", 2);
    let z_key = fn_key(&acme, "z", 3);
    let k_s = fn_key(&acme, "s", 4).id();
    let k_c = fn_key(&acme_empty_child, "c", 5).id();

    let list = make_list(
        "/src/n2.cpp",
        vec![
            Space {
                space: legacy.clone(),
                opened: true,
                wide: vec![entry(k_g, 1, 1, "legacy::g()")],
                local: vec![],
            },
            Space {
                space: acme.clone(),
                opened: true,
                wide: vec![
                    entry(y_key.id(), 2, 1, "acme::y()"),
                    entry(z_key.id(), 3, 1, "acme::z()"),
                ],
                local: vec![entry(k_s, 4, 1, "acme::s()")],
            },
            Space { space: acme_empty.clone(), opened: true, wide: vec![], local: vec![] },
            Space {
                space: acme_empty_child.clone(),
                opened: true,
                wide: vec![entry(k_c, 5, 1, "acme::empty_sub::child::c()")],
                local: vec![],
            },
        ],
    );

    let chain_rules = RuleTable::new(vec![
        relocate_ns(Parent::Root, "legacy", Parent::Root, "acme"),
        relocate_ns(Parent::Root, "acme", Parent::Root, "modern"),
    ])
    .unwrap();

    // 1. Moved overridden `acme` whose direct members are ALL `unlisted`: 0 entries.
    let res = run_enum(
        std::slice::from_ref(&list),
        &chain_rules,
        &Amend {
            members: &[acme.id()],
            unlisted: &[y_key.id(), z_key.id(), k_s],
            unlisted_parents: &[acme.id()],
            ..Amend::default()
        },
    );
    assert!(res.existing.is_empty() && res.existing_local.is_empty(), "{res:?}");
    assert_eq!(members_lines(&res), [("acme".to_owned(), 0)]);

    // 2. Moved overridden `acme` whose direct members are a mix of produced
    //    (`y`, `z`) and `unlisted` (`s`): 0 entries.
    let produce_fn = |k: &Key, new_name: &str| Rule {
        parent: Parent::Root,
        kind: KeyKind::Function,
        name: ident(new_name),
        disc: k.disc,
        to_parent: k.parent,
        to_name: k.name.clone(),
    };
    let rules_prod_yz = RuleTable::new(vec![
        relocate_ns(Parent::Root, "legacy", Parent::Root, "acme"),
        relocate_ns(Parent::Root, "acme", Parent::Root, "modern"),
        produce_fn(&y_key, "yy"),
        produce_fn(&z_key, "zz"),
    ])
    .unwrap();
    let res = run_enum(
        std::slice::from_ref(&list),
        &rules_prod_yz,
        &Amend {
            members: &[acme.id()],
            unlisted: &[k_s],
            unlisted_parents: &[acme.id()],
            ..Amend::default()
        },
    );
    assert!(res.existing.is_empty() && res.existing_local.is_empty(), "{res:?}");
    assert_eq!(members_lines(&res), [("acme".to_owned(), 0)]);

    // 3. Moved overridden `acme` whose members are ALL produced (no local `s`).
    let list_wide_only = make_list(
        "/src/n2_wide.cpp",
        vec![
            Space {
                space: legacy,
                opened: true,
                wide: vec![entry(k_g, 1, 1, "legacy::g()")],
                local: vec![],
            },
            Space {
                space: acme.clone(),
                opened: true,
                wide: vec![
                    entry(y_key.id(), 2, 1, "acme::y()"),
                    entry(z_key.id(), 3, 1, "acme::z()"),
                ],
                local: vec![],
            },
        ],
    );
    let res = run_enum(
        std::slice::from_ref(&list_wide_only),
        &rules_prod_yz,
        &Amend { members: &[acme.id()], ..Amend::default() },
    );
    assert!(res.existing.is_empty() && res.existing_local.is_empty(), "{res:?}");
    assert_eq!(members_lines(&res), [("acme".to_owned(), 0)]);

    // 4. Moved overridden `acme::empty_sub` with no direct members (its nested
    //    `child` remains `Produced`): 0 entries.
    let res = run_enum(
        std::slice::from_ref(&list),
        &chain_rules,
        &Amend { members: &[acme_empty.id()], ..Amend::default() },
    );
    assert!(res.existing.is_empty() && res.existing_local.is_empty(), "{res:?}");
    assert_eq!(members_lines(&res), [("acme::empty_sub".to_owned(), 0)]);
    assert!(
        res.existing_openings.is_empty(),
        "produced_members override must not emit existing_openings: {:?}",
        res.existing_openings
    );
}

/// WP-223: `existing_openings` records `(ns_key, file)` ONLY for empty
/// `State::Members` spaces with `opened: true` (excluding `produced_members`
/// overrides and spaces covered by a staying member or child in the same file).
#[test]
fn wp223_existing_openings_selection_rules() {
    use slip_model::declared::ExistingOpening;

    let acme = ns(Parent::Root, "acme");
    let acme_v2 = ns(Parent::Unit(acme.id()), "v2");
    let acme_newlib = ns(Parent::Unit(acme.id()), "newlib");
    let legacy = ns(Parent::Root, "legacy");
    let rules =
        RuleTable::new(vec![relocate_ns(Parent::Root, "legacy", Parent::Root, "acme")]).unwrap();

    // 1. Multi-observer: a.cpp has empty `acme {}`, b.cpp has `acme::d()`,
    //    c.cpp has only `legacy::h()`, d.cpp has `acme { namespace newlib {} }`.
    let k_d = Digest([0x11; 32]);
    let k_f = Digest([0x12; 32]);
    let k_g = Digest([0x13; 32]);
    let k_h = Digest([0x14; 32]);
    let list_a = make_list(
        "/src/a.cpp",
        vec![
            Space { space: acme.clone(), opened: true, wide: vec![], local: vec![] },
            Space {
                space: legacy.clone(),
                opened: true,
                wide: vec![entry(k_f, 2, 1, "legacy::f()")],
                local: vec![],
            },
        ],
    );
    let list_b = make_list(
        "/src/b.cpp",
        vec![
            Space {
                space: acme.clone(),
                opened: true,
                wide: vec![entry(k_d, 1, 1, "acme::d()")],
                local: vec![],
            },
            Space {
                space: legacy.clone(),
                opened: true,
                wide: vec![entry(k_g, 2, 1, "legacy::g()")],
                local: vec![],
            },
        ],
    );
    let list_c = make_list(
        "/src/c.cpp",
        vec![Space {
            space: legacy.clone(),
            opened: true,
            wide: vec![entry(k_h, 1, 1, "legacy::h()")],
            local: vec![],
        }],
    );
    let list_d = make_list(
        "/src/d.cpp",
        vec![
            Space { space: acme.clone(), opened: true, wide: vec![], local: vec![] },
            Space { space: acme_newlib.clone(), opened: true, wide: vec![], local: vec![] },
        ],
    );

    let res = run_enum(&[list_a, list_b, list_c, list_d], &rules, &Amend::default());
    assert!(res.existing.contains(&k_d), "b.cpp's acme::d() in existing");
    assert!(res.existing.contains(&acme_newlib.id()), "d.cpp's acme::newlib listed whole");
    assert_eq!(
        res.existing_openings,
        vec![ExistingOpening { key: acme.id(), file: b"/src/a.cpp".to_vec() }],
        "only empty a.cpp emits an existing_opening; b.cpp (wide) and d.cpp (whole child) are covered"
    );
    assert!(res.review.contains(&ReviewLine::Opening {
        key: acme.id(),
        name: "acme".to_owned(),
        file: b"/src/a.cpp".to_vec(),
    }));

    // 2. Empty nested target: `relocate legacy => acme :: v2` where `acme::v2 {}` is empty.
    let nested_rules =
        RuleTable::new(vec![relocate_ns(Parent::Root, "legacy", Parent::Unit(acme.id()), "v2")])
            .unwrap();
    let list_nested = make_list(
        "/src/nested.cpp",
        vec![
            Space { space: acme.clone(), opened: true, wide: vec![], local: vec![] },
            Space { space: acme_v2.clone(), opened: true, wide: vec![], local: vec![] },
            Space {
                space: legacy,
                opened: true,
                wide: vec![entry(k_f, 3, 1, "legacy::f()")],
                local: vec![],
            },
        ],
    );
    let res_nested = run_enum(&[list_nested], &nested_rules, &Amend::default());
    assert!(res_nested.existing.is_empty() && res_nested.existing_local.is_empty());
    assert_eq!(
        res_nested.existing_openings,
        vec![ExistingOpening { key: acme_v2.id(), file: b"/src/nested.cpp".to_vec() }],
        "only empty target acme::v2 emits an existing_opening; Plain parent acme does not"
    );
}
