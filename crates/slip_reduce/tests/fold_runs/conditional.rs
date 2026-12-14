//! WP-436 conditional disposition and cuts. These tests use only merged facts.

use super::*;
use StayerRunEdge::{Brace, Neighbour, Row};

const MODES: [CondCover; 2] = [CondCover::Off, CondCover::On];

fn conditional((lo, hi): (u64, u64), arms: &[(u64, u64)], read: &[usize]) -> Vec<MemberBarrier> {
    let mut rows = vec![bar(lo, hi, BarrierKind::ConditionalChain)];
    for (i, &(start, end)) in arms.iter().enumerate() {
        rows.push(bar(start, end, BarrierKind::ConditionalBranch));
        if read.contains(&i) {
            rows.push(bar(start, end, BarrierKind::ReadConditionalBranch));
        }
    }
    rows
}

fn entities(rows: &[MemberUnit]) -> Vec<OwnershipEntry> {
    rows.iter()
        .map(|m| m.key)
        .collect::<BTreeSet<_>>()
        .into_iter()
        .map(|key| ent(key, key.0[0] < M1, &format!("unit{}", key.0[0])))
        .collect()
}

fn fixture(
    mode: CondCover,
    mut members: Vec<MemberUnit>,
    mut barriers: Vec<MemberBarrier>,
    pins: &[Digest],
) -> FoldOutput {
    members.sort_unstable();
    barriers.sort_unstable();
    let mut options = opts();
    options.cond_cover = mode;
    options.pins = pins.to_vec();
    fold_with(
        entities(&members),
        vec![opening(&["legacy"], 0, 100, members, barriers)],
        &mut options,
    )
}

fn wrapped(out: &FoldOutput, expected: &[StayerRun]) {
    assert_eq!(runs_at(out, 0), expected);
    assert!(refusals_at(out, 0).is_empty(), "{:?}", refusals_at(out, 0));
    assert!(kind41(out).is_some());
}

fn root_refusal(out: &FoldOutput, pins: &[Digest]) {
    assert!(runs_at(out, 0).is_empty(), "{:?}", runs_at(out, 0));
    assert_eq!(
        refusals_at(out, 0),
        vec![(0, 100, BlockRefusalKind::StayNotHonoured, pins.to_vec())]
    );
    assert!(kind41(out).is_none());
}

fn census(out: &FoldOutput) -> BTreeMap<&str, u64> {
    out.counters
        .iter()
        .filter_map(|counter| {
            counter.name.strip_prefix("m4.fold.cond_").map(|name| (name, counter.value))
        })
        .collect()
}

#[test]
fn wp436_stay_chain_without_an_outer_stayer_anchors_to_movers() {
    let arms = [(33, 46), (49, 60)];
    for active in [0, 1] {
        let (lo, hi) = arms[active];
        for mode in MODES {
            let out = fixture(
                mode,
                vec![mem(12, 20, d(M1)), mem(lo + 2, hi - 2, d(S1)), mem(80, 90, d(M2))],
                conditional((30, 64), &arms, &[active]),
                &[],
            );
            if mode == CondCover::On {
                wrapped(&out, &[anchored_run(20, 80, &[d(S1)], [Neighbour, Neighbour])]);
            } else {
                root_refusal(&out, &[d(M1), d(M2)]);
            }
        }
    }
}

#[test]
fn wp436_stay_chain_with_one_or_two_stayer_neighbours() {
    let arms = [(33, 46), (49, 60)];
    let leading = [(true, false), (false, true), (true, true)];
    for (left, right) in leading {
        for active in [0, 1] {
            let (lo, hi) = arms[active];
            for mode in MODES {
                let l = if left { S2 } else { M1 };
                let r = if right { S3 } else { M2 };
                let mut keys = vec![d(S1)];
                keys.extend([left.then_some(d(S2)), right.then_some(d(S3))].into_iter().flatten());
                let out = fixture(
                    mode,
                    vec![
                        mem(10, 12, d(M1)),
                        mem(15, 20, d(l)),
                        mem(lo + 2, hi - 2, d(S1)),
                        mem(80, 85, d(r)),
                        mem(90, 95, d(M2)),
                    ],
                    conditional((30, 64), &arms, &[active]),
                    &[],
                );
                if mode == CondCover::On {
                    let (lo, le) = if left { (15, Row) } else { (20, Neighbour) };
                    let (hi, re) = if right { (85, Row) } else { (80, Neighbour) };
                    wrapped(&out, &[anchored_run(lo, hi, &keys, [le, re])]);
                } else {
                    root_refusal(&out, &[d(M1), d(M2)]);
                }
            }
        }
    }
}

#[test]
fn wp436_stay_chain_first_or_last_anchors_at_the_brace() {
    for (chain, arms, moving, expected) in [
        (
            (10, 55),
            [(15, 30), (35, 50)],
            (65, 80),
            anchored_run(2, 65, &[d(S1)], [Brace, Neighbour]),
        ),
        (
            (40, 94),
            [(45, 65), (70, 90)],
            (15, 30),
            anchored_run(30, 99, &[d(S1)], [Neighbour, Brace]),
        ),
    ] {
        for active in [0, 1] {
            let (lo, hi) = arms[active];
            for mode in MODES {
                let out = fixture(
                    mode,
                    vec![mem(lo + 2, hi - 2, d(S1)), mem(moving.0, moving.1, d(M1))],
                    conditional(chain, &arms, &[active]),
                    &[],
                );
                if mode == CondCover::On {
                    wrapped(&out, std::slice::from_ref(&expected));
                } else {
                    root_refusal(&out, &[d(M1)]);
                }
            }
        }
    }
}

#[test]
fn wp436_empty_chain_joins_two_stayers_and_never_extends_an_edge() {
    // F2's single unread branch and its empty taken sibling variant.
    for (arms, active) in [
        (&[(40, 55)][..], &[][..]),
        (&[(32, 38), (40, 55)][..], &[0][..]),
        (&[(32, 38), (40, 55)][..], &[1][..]),
    ] {
        for mode in MODES {
            let bars = conditional((30, 65), arms, active);
            let out = fixture(
                mode,
                vec![mem(10, 20, d(S1)), mem(70, 80, d(S2)), mem(85, 95, d(M1))],
                bars.clone(),
                &[],
            );
            if mode == CondCover::On {
                wrapped(&out, &[run(10, 80, &[d(S1), d(S2)])]);
            } else {
                root_refusal(&out, &[d(M1)]);
            }
            for (l, r, expected) in [(S1, M1, (10, 20)), (M1, S1, (70, 80))] {
                let edge =
                    fixture(mode, vec![mem(10, 20, d(l)), mem(70, 80, d(r))], bars.clone(), &[]);
                wrapped(&edge, &[run(expected.0, expected.1, &[d(S1)])]);
            }
        }
    }
}

#[test]
fn wp436_move_chain_separates_stayers_in_both_arm_orders() {
    let arms = [(33, 44), (50, 60)];
    for active in [0, 1] {
        let (lo, hi) = arms[active];
        for mode in MODES {
            let out = fixture(
                mode,
                vec![mem(10, 20, d(S1)), mem(lo + 2, hi - 2, d(M1)), mem(70, 80, d(S2))],
                conditional((30, 65), &arms, &[active]),
                &[],
            );
            wrapped(&out, &[run(10, 20, &[d(S1)]), run(70, 80, &[d(S2)])]);
        }
    }
}

#[test]
fn wp436_split_pins_only_internal_movers_and_preserves_other_runs() {
    let arms = [(33, 48), (52, 67)];
    for active in [0, 1] {
        let (lo, _) = arms[active];
        let rows = vec![
            mem(lo + 1, lo + 5, d(S1)),
            mem(lo + 7, lo + 11, d(M1)),
            mem(75, 80, d(M2)),
            mem(85, 90, d(S2)),
        ];
        for mode in MODES {
            let bars = conditional((30, 71), &arms, &[active]);
            let out = fixture(mode, rows.clone(), bars.clone(), &[]);
            assert_eq!(runs_at(&out, 0), vec![run(85, 90, &[d(S2)])]);
            assert_eq!(
                refusals_at(&out, 0),
                vec![(30, 71, BlockRefusalKind::CondSplit, vec![d(M1)])]
            );
            assert_eq!(census(&out)["split"], 1);
            let cured = fixture(mode, rows.clone(), bars, &[d(M1)]);
            assert_eq!(census(&cured)["stay"], 1);
            if mode == CondCover::On {
                wrapped(
                    &cured,
                    &[
                        anchored_run(2, 75, &[d(S1), d(M1)], [Brace, Neighbour]),
                        run(85, 90, &[d(S2)]),
                    ],
                );
            } else {
                root_refusal(&cured, &[d(M2)]);
            }
        }
    }
}

#[test]
fn wp436_nested_split_records_its_exact_range_on_the_migration_root() {
    let outer = vec![mem(10, 18, d(M2))];
    let inner = vec![mem(35, 39, d(S1)), mem(41, 45, d(M1))];
    let branches = conditional((30, 65), &[(33, 47), (50, 62)], &[0]);
    let mut options = opts();
    options.cond_cover = CondCover::On;
    let out = fold_with(
        entities(&[outer.clone(), inner.clone()].concat()),
        vec![
            opening(&["legacy"], 0, 100, outer, vec![]),
            opening(&["legacy", "nested"], 23, 80, inner, branches),
        ],
        &mut options,
    );
    assert_eq!(refusals_at(&out, 0), vec![(30, 65, BlockRefusalKind::CondSplit, vec![d(M1)])]);
    assert!(refusals_at(&out, 23).is_empty());
}

#[test]
fn wp436_nested_chains_use_the_outermost_unread_chain_and_stay_in_context() {
    let inside = [(35, 43), (47, 54)];
    for active in [0, 1] {
        let (slo, shi) = inside[active];
        for mode in MODES {
            let inner = conditional((31, 58), &inside, &[active]);
            let outer_arms = [(15, 72), (78, 88)];
            let both_unread = [conditional((10, 91), &outer_arms, &[0]), inner.clone()].concat();
            let out = fixture(
                mode,
                vec![mem(4, 8, d(M1)), mem(slo + 1, shi - 1, d(S1)), mem(93, 97, d(M2))],
                both_unread,
                &[],
            );
            if mode == CondCover::On {
                wrapped(&out, &[anchored_run(8, 93, &[d(S1)], [Neighbour, Neighbour])]);
            } else {
                root_refusal(&out, &[d(M1), d(M2)]);
            }
            assert_eq!(census(&out)["stay"], 1, "nested selected chain counted twice");

            let inner_unread = [conditional((10, 91), &outer_arms, &[0, 1]), inner].concat();
            for (lo, hi, same_context) in [(19, 24, true), (4, 8, false)] {
                let out = fixture(
                    mode,
                    vec![mem(lo, hi, d(M1)), mem(slo + 1, shi - 1, d(S1)), mem(61, 67, d(M2))],
                    inner_unread.clone(),
                    &[],
                );
                if mode == CondCover::On && same_context {
                    wrapped(&out, &[anchored_run(24, 61, &[d(S1)], [Neighbour, Neighbour])]);
                } else {
                    root_refusal(&out, &[d(M1), d(M2)]);
                }
                assert_eq!(census(&out)[if same_context { "stay" } else { "stuck" }], 1);
            }
        }
    }
}

#[test]
fn wp436_unread_chain_wholly_inside_nested_opening_belongs_to_that_opening() {
    let arms = [(32, 42), (46, 55)];
    for active in [0, 1] {
        let (lo, hi) = arms[active];
        for mode in MODES {
            let mut barriers = conditional((29, 60), &arms, &[active]);
            barriers.sort_unstable();
            let mut options = opts();
            options.cond_cover = mode;
            let out = fold_with(
                vec![
                    OwnershipEntry {
                        name: "legacy::inner::S1".to_owned(),
                        namespace_path: vec![b"legacy".to_vec(), b"inner".to_vec()],
                        ..ent(d(S1), true, "")
                    },
                    ent(d(M1), false, "M1"),
                ],
                vec![
                    opening(&["legacy"], 0, 100, vec![mem(85, 95, d(M1))], barriers.clone()),
                    opening(
                        &["legacy", "inner"],
                        20,
                        70,
                        vec![mem(lo + 2, hi - 2, d(S1))],
                        barriers,
                    ),
                ],
                &mut options,
            );
            assert_eq!(census(&out)["stay"], 1);
            assert_eq!(census(&out)["stuck"], 0);
            if mode == CondCover::On {
                assert!(runs_at(&out, 0).is_empty());
                assert!(refusals_at(&out, 0).is_empty());
                assert_eq!(runs_at(&out, 20), vec![anchored_run(22, 69, &[d(S1)], [Brace, Brace])]);
                assert!(kind41(&out).is_some());
            } else {
                root_refusal(&out, &[d(M1)]);
                assert!(runs_at(&out, 20).is_empty());
            }
        }
    }
}

#[test]
fn wp436_nested_opening_inside_unread_chain_leaves_its_stayer_uncovered() {
    let arms = [(25, 55), (58, 70)];
    for active in [0, 1] {
        let (lo, hi) = arms[active];
        for mode in MODES {
            let mut barriers = conditional((20, 75), &arms, &[active]);
            barriers.sort_unstable();
            let mut options = opts();
            options.cond_cover = mode;
            let out = fold_with(
                vec![
                    OwnershipEntry {
                        name: "legacy::inner::S1".to_owned(),
                        namespace_path: vec![b"legacy".to_vec(), b"inner".to_vec()],
                        ..ent(d(S1), true, "")
                    },
                    ent(d(M1), false, "M1"),
                ],
                vec![
                    opening(&["legacy"], 0, 100, vec![mem(85, 95, d(M1))], barriers),
                    opening(
                        &["legacy", "inner"],
                        lo + 1,
                        hi - 1,
                        vec![mem(lo + 4, hi - 3, d(S1))],
                        Vec::new(),
                    ),
                ],
                &mut options,
            );
            root_refusal(&out, &[d(M1)]);
            assert!(runs_at(&out, lo + 1).is_empty());
            assert!(refusals_at(&out, lo + 1).is_empty());
        }
    }
}

#[test]
fn wp436_neighbour_may_be_a_nested_opening_in_the_same_context() {
    let arms = [(34, 43), (47, 58)];
    for active in [0, 1] {
        let (lo, hi) = arms[active];
        for mode in MODES {
            let mut barriers = conditional((30, 64), &arms, &[active]);
            barriers.sort_unstable();
            let mut options = opts();
            options.cond_cover = mode;
            let out = fold_with(
                vec![
                    ent(d(S1), true, "S1"),
                    OwnershipEntry {
                        name: "legacy::inner::M1".to_owned(),
                        namespace_path: vec![b"legacy".to_vec(), b"inner".to_vec()],
                        ..ent(d(M1), false, "")
                    },
                ],
                vec![
                    opening(&["legacy"], 0, 100, vec![mem(lo + 2, hi - 2, d(S1))], barriers),
                    opening(&["legacy", "inner"], 10, 25, vec![mem(14, 20, d(M1))], Vec::new()),
                ],
                &mut options,
            );
            if mode == CondCover::On {
                wrapped(&out, &[anchored_run(25, 99, &[d(S1)], [Neighbour, Brace])]);
            } else {
                root_refusal(&out, &[d(M1)]);
            }
        }
    }
}

#[test]
fn wp436_any_unread_elif_arm_makes_the_whole_chain_indivisible() {
    let arms = [(23, 38), (42, 57), (61, 77)];
    for unread in 0..arms.len() {
        let active: Vec<_> = (0..arms.len()).filter(|&i| i != unread).collect();
        let mut members = vec![mem(8, 14, d(M1)), mem(85, 93, d(M2))];
        members.extend(
            active.iter().zip([S1, S2]).map(|(&i, key)| mem(arms[i].0 + 2, arms[i].1 - 2, d(key))),
        );
        for mode in MODES {
            let out = fixture(mode, members.clone(), conditional((20, 81), &arms, &active), &[]);
            if mode == CondCover::On {
                wrapped(&out, &[anchored_run(14, 85, &[d(S1), d(S2)], [Neighbour, Neighbour])]);
            } else {
                root_refusal(&out, &[d(M1), d(M2)]);
            }
        }
    }
}

#[test]
fn wp436_adjacent_unread_chains_join_only_when_both_have_stayers() {
    let left = [(24, 32), (35, 42)];
    let right = [(49, 57), (61, 69)];
    for active in [0, 1] {
        let (slo, shi) = left[active];
        let (rlo, rhi) = right[1 - active];
        let bars =
            [conditional((20, 45), &left, &[active]), conditional((45, 73), &right, &[1 - active])]
                .concat();
        for mode in MODES {
            let rows = vec![mem(9, 16, d(M1)), mem(slo + 1, shi - 1, d(S1)), mem(81, 89, d(M2))];
            let out = fixture(mode, rows.clone(), bars.clone(), &[]);
            root_refusal(&out, &[d(M1), d(M2)]);

            let mut both = rows;
            both.push(mem(rlo + 1, rhi - 1, d(S2)));
            let out = fixture(mode, both, bars.clone(), &[]);
            if mode == CondCover::On {
                wrapped(&out, &[anchored_run(16, 81, &[d(S1), d(S2)], [Neighbour, Neighbour])]);
            } else {
                root_refusal(&out, &[d(M1), d(M2)]);
            }
        }
    }
}

#[test]
fn wp436_inside_unit_rows_are_suppressed_and_crossing_one_is_uncovered() {
    for mode in MODES {
        let mut bars = conditional((30, 70), &[(33, 65)], &[]);
        bars.push(bar(33, 65, BarrierKind::SkippedGroup));
        let inside = fixture(mode, vec![mem(20, 75, d(S1)), mem(85, 95, d(M1))], bars, &[]);
        wrapped(&inside, &[run(20, 75, &[d(S1)])]);
        assert!(census(&inside).is_empty());

        // A unit straddles the end of the unread arm. Its row can be
        // contained by the whole chain or cross the chain's final cut.
        let bars = conditional((30, 72), &[(34, 50), (54, 68)], &[1]);
        for end in [61, 75] {
            let out = fixture(
                mode,
                vec![mem(10, 20, d(M1)), mem(40, end, d(S1)), mem(85, 95, d(M2))],
                bars.clone(),
                &[],
            );
            if end == 61 && mode == CondCover::On {
                wrapped(&out, &[anchored_run(20, 85, &[d(S1)], [Neighbour, Neighbour])]);
            } else {
                root_refusal(&out, &[d(M1), d(M2)]);
            }
        }
    }
}

#[test]
fn wp436_keeps_a_skipped_barrier_from_a_different_reading() {
    for mode in MODES {
        for witnessed_skip in [false, true] {
            let mut barriers = conditional((30, 67), &[(33, 46), (50, 63)], &[0]);
            let span = if witnessed_skip { (33, 46) } else { (50, 63) };
            barriers.push(bar(span.0, span.1, BarrierKind::SkippedGroup));
            let out = fixture(mode, vec![mem(36, 41, d(S1)), mem(80, 90, d(M1))], barriers, &[]);
            root_refusal(&out, &[d(M1)]);
            assert_eq!(census(&out)["stuck"], 1);
        }
    }
}

#[test]
fn wp436_hard_barrier_in_chain_leaves_stayer_uncovered() {
    for mode in MODES {
        for hard in [BarrierKind::Include, BarrierKind::MacroExpansion, BarrierKind::Unrecognised] {
            let mut barriers = conditional((30, 65), &[(33, 44), (48, 61)], &[0]);
            barriers.push(bar(39, 39, hard));
            let out = fixture(mode, vec![mem(35, 38, d(S1)), mem(75, 80, d(M1))], barriers, &[]);
            root_refusal(&out, &[d(M1)]);
        }
    }
}

#[test]
fn wp436_cannot_leave_an_uncertified_rowless_chain_between_stayers() {
    let arms = [(33, 40), (44, 51)];
    for active in [0, 1] {
        let (lo, hi) = arms[1 - active];
        let mut barriers = conditional((29, 55), &arms, &[active]);
        barriers.push(bar(lo, hi, BarrierKind::SkippedGroup));
        for mode in MODES {
            let members = vec![mem(15, 20, d(S1)), mem(70, 75, d(S2)), mem(94, 97, d(M1))];
            let flanked = fixture(mode, members.clone(), barriers.clone(), &[]);
            root_refusal(&flanked, &[d(M1)]);
            assert_eq!(census(&flanked)["stuck"], 1);

            let (inside_lo, inside_hi) = arms[active];
            for (start, end) in [(inside_lo + 1, inside_hi - 1), (60, 63)] {
                let mut with_mover = members.clone();
                with_mover.push(mem(start, end, d(M2)));
                let separated = fixture(mode, with_mover, barriers.clone(), &[]);
                wrapped(&separated, &[run(15, 20, &[d(S1)]), run(70, 75, &[d(S2)])]);
            }
            let mut different_arms = barriers.clone();
            different_arms.extend(conditional((5, 92), &[(9, 60), (64, 88)], &[0, 1]));
            let separate_contexts = fixture(mode, members, different_arms, &[]);
            wrapped(&separate_contexts, &[run(15, 20, &[d(S1)]), run(70, 75, &[d(S2)])]);
        }
    }
}

#[test]
fn wp436_all_read_arms_keep_per_branch_runs_in_both_modes() {
    for mode in MODES {
        for swap in [false, true] {
            let (left, right) = if swap { (S2, S1) } else { (S1, S2) };
            let out = fixture(
                mode,
                vec![mem(35, 40, d(left)), mem(53, 58, d(right)), mem(75, 85, d(M1))],
                conditional((30, 67), &[(33, 46), (50, 63)], &[0, 1]),
                &[],
            );
            wrapped(&out, &[run(35, 40, &[d(left)]), run(53, 58, &[d(right)])]);
        }
    }
}
