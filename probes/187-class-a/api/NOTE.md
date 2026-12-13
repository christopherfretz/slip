# Kiln WP-5209 witness at `269127fe0`

The five-line `minimal.cpp` leaves `legacy::Anchor` in its first namespace opening and moves the second opening to `acme`. It keeps the original directive and tries placing `using namespace ::acme;` immediately after it, omitting it, or placing it before `int tail;` after the dependent comparison. The runner changes the comparison to `!=` for a second run to expose its rewritten `operator==` candidate.

Build the runner against the prebuilt Kiln `269127fe01bbb28691f00f4923f0f74bf92bb19c` debug rlibs with the matching Rust toolchain and linker flags. On the shared host:

```sh
. /Volumes/AgentWork/slip-gpt-helper/.tooling/wp278-env.sh
export TMPDIR=/build/probe187-check/api
mkdir -p "$TMPDIR"
./probes/187-class-a/api/run.sh /build/wp433-check/269/target/debug/deps
```

The runner also accepts a source path and, for an included directive, its file basename. This allows replay of the anchored r2/r3 sources and both translation units of the Step 1 independent-observer control.

| Minimal `==` question | Before the split | Pair before lookup | Pair omitted | Pair after lookup |
|---|---|---|---|---|
| `WrittenRefs::found_at_definition` and `pattern_ord_routes` | `DeclId(76)` via `minimal.cpp@115` | — | — | — |
| `RequalSession::with_retained_openings` | — | `Ok` | `Ok` | `Ok` |
| `projected_ref_owner` of the operator row | — | `DependentName` | `DependentName` | `DependentName` |
| `respell_admissible` on the as-written operator row | — | `DependentName` | `DependentName` | `DependentName` |
| Generic `NamespaceLookupAt::lookup` at the operator | `{DeclId(76)}` | `{DeclId(76)}` | `NotFound` | `NotFound` |

For `!=`, Kiln's search record includes `operator!=` and `operator==`. The generic lookup returns no direct `operator!=` in all four views. It finds the rewritten `operator==` before the split and with the earlier pair, and loses it with the omitted or late pair. The row-targeted queries again report `DependentName` in all three projections.

Anchored r2 at `a.cpp@96` and anchored r3 at `dep/lock.h@177` behave like the minimal example. The independent observer control uses the same dependent header and the same proposed insertion in `route.h`. Its first observer has a recorded route through `route.h` and the generic lookup retains the operator with the pair. Its second observer finds the candidate through `fixed.h` and reads `route.h` only after the lookup. It loses the moved candidate even with the proposed insertion.

The session constructor checks placement and namespace nomination. The positioned lookup reports declaration identities without the directive path. WP-5209 needs to expose the ordinary definition-time candidate identities and the projected route through the paired directive for the actual `WrittenRefId`, preserving rewritten candidates. The witness concerns ordinary lookup only. The runner does not substitute for that certificate.
