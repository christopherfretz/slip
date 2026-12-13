# -187 step 1 Class A measurement

Base Slip `e527157492bfaa1f9911e7bd16b70f7ec6a5e71b`, Kiln `9ab0b8f27ce86624ba9a16af58cf0e47ecfff562`. Attribution is section 3 of `probes/185-c1-attribution/NOTE.md` at `c32f94f8e3831c414b4db690cdbaf00d90cab378`. Its estimate of approximately 832 main stayers includes the `NativeFormatting.cpp` dependent comparison and the read-only `<mutex>` fold. That estimate is a single-root attribution and a ceiling on those roots' contributions.

The probe retains the concrete Kiln route for a fixed-holder, definition-time dependent operator with a single explicit, owned global directive to the source root. The directive and its semicolon must be file text and precede the operator in Kiln's translation-unit order, including when an include separates them. Directive-free routes, other operator holds, using-shadows, block scope and unavailable route evidence follow the existing fold. An independent ordinary seed for the same key in any observer still pins it.

Fold tries the ordinary closure without the nominated seeds, runs the existing U1 evaluator and restores each seed whose own directive does not get a pair or guarded pair. It reruns the stay closure after restoring seeds. The CLI also checks for the actual accepted insertion at the semicolon and rejects the measurement if a pair is missing from the final accepted set.

`store/class-a.<round>` lists active bypasses as tab-separated status, unit key, lookup file and offset, directive file and offset, and pair insertion offset. `paired` means the reduced edit set contains the insertion, `missing` means the accepted set lacks it, and `unapplied` means the round's edit set refused. Inspect the final accepted round for pairs and every round for misses. Run hub `lib-support-slice` and `support` against the base and record movers, wrong, reliable files and Clang outcomes. A shipping rule would require Kiln to prove the definition-time found set survives the projection.

`replay.sh` compares the attribution's r2 and r3 inputs with variants that add an independent stayer to the nominated namespace. The latter retain a reason for U1 to pair the directive if the candidate moves. It also replays a block-scope directive and a second observer of the read-only template where the paired directive appears after the lookup site. Use a `SLIP` binary built from this branch and a repository with the attribution commit fetched.

## Local replay

All six cases converged in one round. Clang 19.1.7 accepted every emitted overlay. Both anchored overlays also returned `verdict verified` with zero findings from `slip verify --round 0` after parsing the pre-image under the same plan and passing the run's `--declared` container and `--overlay` id.

| Case | Movers | Stayers | Audited skipped routes |
|---|---:|---:|---|
| r2 original | 1 | 1 | 0 |
| r2 with `Anchor` | 2 | 1 | 1 at `a.cpp@96` |
| r3 original | 1 | 1 | 0 |
| r3 with `Anchor` | 2 | 1 | 1 at `dep/lock.h@177` |
| r2 block directive | 1 | 2 | 0 |
| r3 second observer with late directive | 1 | 2 | 0 |

The originals retain the operators with `S6 ordinary_lookup` because the trial without the seed would retarget their directives. The anchored cases have a paired insertion at `a.cpp@40`. Both negative controls retain the operator with `S6 ordinary_lookup`. The second-observer case still pairs `route.h`, while the read-only template's earlier lookup in the other TU retains the operator.

`cargo test -p slip_reduce --test fold` passed 115 tests, including the independent-seed and U1 controls. The hub runs remain the corpus measurement.
