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
            | ReviewLine::Given { key, name, .. } => (name.as_str(), *key),
        })
        .collect();
    assert!(
        review_keys.len() >= 5 && review_keys.windows(2).all(|w| w[0] <= w[1]),
        "review not sorted by (name, key): {review_keys:?}"
    );
    assert_eq!(review_keys[0].0, "acme::alpha()");
    assert_eq!(review_keys.last().unwrap().0, "acme::zeta()");
}
