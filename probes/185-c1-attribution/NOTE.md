# C-1 + O1 + -185 on lib-support-slice: attribution

Run under study: Slip 1aeb73910 (`probes/185-c1-o1`, -166 C-1 head + -185), Kiln
ce4823440 (O1), evidence `probes/185-c1-o1-evidence` a042d5b1e, `evidence/m185c1/`.
Result: unfinished at max_rounds=8, plan refused for 140/151 units, 0 files, movers
1672 -> 744 (26.2%), pins 797, wrong 0. Main for comparison: `probes/168-slice`
(553db8703 = main's -168), 938/2842 (33.0%), accepted in round 6.

Local repros below were run with Slip 1aeb73910 built against Kiln main d57459ef4
(contains O1 735df7214), using `run.sh` (from `probes/k166-repros`):
`SLIP=<slip> CXX=clang++ ./run.sh <dir>`. `tools/stay_roots.py` does the stayer
root attribution: `stay_roots.py <run>/explain <round> [--rule R] [--top N]`.

## (1) Why 140 units are refused

All 140 refusals come from one cause: the edit set was refused in every round
(`edit_set_state: refused`), and `plan_state` is `refused`. No unit was refused on
its own merits. Per unit (`summary.json` `final_refusal_reasons`):

- 106 units `edit_set_refused:spell_rejected` only: the unit is clean, but the
  plan is all-or-nothing.
- 31 units `rq_unemitted` + `spell_rejected`: they host one of the refused sites
  or a requalification left unemitted because of one.
- 3 more are counted refused with no reason of their own. 11 are unchanged.

The edit set is refused because sites are left that the pins never clear. The
last round has 14 `spell_rejected` sites, 11 of them `pin none`:

| sites | reason (Kiln, session) | representative | class |
|---|---|---|---|
| 9 | `kiln_qualifier_unstable@with_split_segments`, pin none (`units_stay`) | `lib/Support/Path.cpp:42` `Style::native` after `namespace { using llvm::sys::path::Style; }` | k166 g13 (Kiln request) |
| 1 | same, pin none | `lib/Support/FileOutputBuffer.cpp:98` `using namespace sys::fs;` | k166 g1 / WP-5160 (Kiln) |
| 1 | same, pin none | `lib/Support/SlowDynamicAPInt.cpp:15` `using namespace detail;` | g1 / WP-5160 |
| 2 | same, still pinnable (5 pins each) | `lib/Support/SipHash.cpp:24`, `xxhash.cpp:64` `using namespace support;` | g1 / WP-5160, see r1 |
| 1 | `kiln_no_evidence@with_split_segments` | `include/llvm/Support/Chrono.h:46` `UtcTime<seconds>(seconds(T))` under `using namespace std::chrono;` | r4 (Kiln request) |

g1 and g13 reproduce unchanged at Kiln d57459ef4 (`probes/k166-repros`, same
output as filed). Round 1 has the same structure at a larger scale: 879 block
refusals (814 `spell_rejected`), 28 `pin none` (21 `divergent`, 6
`spell_rejected`, 1 `contested`).

## (2) Why it doesn't converge

| round | movers | stayers | pins added | pins total | block refusals | contested | divergent | pin none |
|---|---|---|---|---|---|---|---|---|
| 1 | 1672 | 1167 | 438 | 438 | 879 | 104 | 21 | 28 |
| 2 | 1143 | 1696 | 242 | 680 | 174 | 64 | 15 | 25 |
| 3 | 883 | 1956 | 29 | 709 | 56 | 1 | 15 | 25 |
| 4 | 843 | 1996 | 27 | 736 | 23 | 0 | 7 | 17 |
| 5 | 816 | 2023 | 28 | 764 | 27 | 0 | 1 | 11 |
| 6 | 778 | 2061 | 17 | 781 | 17 | 1 | 1 | 12 |
| 7 | 761 | 2078 | 16 | 797 | 18 | 0 | 0 | 11 |
| 8 | 744 | 2095 | (last) | 797 | 14 | 0 | 0 | 11 |

(Main: pins 334, 167, 46, 16, 4, 0, accepted in round 6 at 938.)

It does not oscillate. No entity flips: the stay seed set only grows
(1211, 1765, 2026, 2066, 2093, 2131, 2148, 2165, with 0 dropped between rounds),
and movers fall in every round. It is also not merely slow. It is stuck: from
round 5 on, the same 11 `pin none` sites refuse every round, so no number of rounds
can produce an accepted plan. Meanwhile the pinnable sites keep losing movers:

- The drip in rounds 4-8 comes from the g1 nominee sites (`using namespace sys;`
  in Process.cpp, Program.cpp and Unix/Process.inc / Program.inc; `using namespace
  support;` in SipHash.cpp and xxhash.cpp; `using namespace detail;` in
  SlowDynamicAPInt.cpp). Each round they refuse again, and the pin picks the
  next members those units reach through the nominee:
  `support::aligned_ulittle64_t`, then `support::detail::is_cstring`,
  `missing_format_adapter`, `aligned_big_t`, `little_t`;
  `detail::to_float`, then `PunnedPointer`, then nothing (`pin none`);
  `sys::SmartScopedWriter`, then `sys::fs::resize_file`, `sys::StrError`,
  `sys::path::system_temp_directory`. Each pin drags 17-40 seeds by closure.
  The pin cannot cure the site: it only shrinks the nominee's moved part. r1
  shows this in miniature (`pins=4`, movers 4 -> 0).
- The g13 sites (`Style::` in Path.cpp) are `pin none` from round 1. The named
  enum already stays (it is pinned, and 36 stayers are rooted at
  `llvm::sys::path::Style`), so no pin exists.
- One-off sites that did clear by pinning: `vfs::detail::InMemory*`
  (`kiln_unsupported_form`, then `qualifier_unstable`), `detail::DenseMapPair`,
  `FileCollector.cpp` `sys::fs::setLastAccess...`, `Chrono.h` `toUtcTime`.
- `divergent` (21 sites in round 1, `pin none`, gone by round 7) is new with
  C-1 (main: 0). The same header site gets two different replacements from
  different observers: `APInt.h:1560` `llvm::countl_zero(U.VAL)` and its
  siblings, 40 observers each. The spelling ladder answers per TU, and its first
  certified form differs between TUs. `contested` (one TU keeps, another
  replaces) is 104 vs main's 85, and it leaves 50 contested pins (main: 5).

## (3) Last-round stayer classes

Stay seeds 2165 (stayers 2095). Each stayer is attributed to the root of its
`via` chain (`tools/stay_roots.py`). A stayer row carries one parent, so the
counts are what one root holds: upper bounds of what removing it frees.

| class | stayers (C-1) | same on main | owner | est. mover gain |
|---|---|---|---|---|
| A. `S6 ordinary_lookup` seed: a dependent operator in a fixed holder, found through a global `using namespace llvm;` | 812 (NativeFormatting.cpp 695, `<mutex>` 117) | 832 | **Slip** (holds.rs `collect_ordinary_definition` + fold.rs `ordinary_seeds`), repros r2, r3 | 500-800 (+18-28 pts), on main as well as C-1 |
| B. `S6 pin`: spelling refusals and their closure | 981 (797 pins) | 780 (563 pins) | mixed, below | up to ~980 |
| C. `S2 member`: SFINAE trait classes (`yaml::has_ScalarTraits` 105, `support::detail::has_StreamOperator` 88, `has_FormatProvider` 10, `yaml::SequenceElementTraits` 8, ...) and `SmallVectorTemplateBase` 30 | 266 | 256 | Kiln K-3/WP-5133 + Slip C-4 (-171); SmallVector inline bit (Kiln) | ~230 |
| D. `S4 adl:h_imp` (root `llvm::operator*(unsigned long, APInt)`) | 71 | 71 | Slip S4 rule (not investigated here) | <=71 |
| E. `S2 declared_only` (e.g. `operator<<(raw_ostream &, UtcTime)` 15) | 26 | 26 | none: declared, not defined in the slice | 0 |
| F. other (`S7 unnamed_positional` 6, `S1g` 2, `S7` 1) | 9 | 9 | none | 0 |

Class A (no refusal is involved): `NativeFormatting.cpp` `write_unsigned` is a
static template at global scope. `N == static_cast<uint32_t>(N)` is a dependent
operator, and Kiln's definition-time found set holds every `llvm::operator==`
visible through `using namespace llvm;`. holds.rs drops the route's directive as
"in the holder's own text", because the global directive and the global holder
are both fixed. That turns the route into a kind-35 pair (holder Fixed, found
Keyed), and fold.rs seeds each found operator to stay. Their closure stays too:
APInt, APSInt, ArrayRef, DenseMapInfo<...>, ... The plan pairs that directive, so
the moved operators remain in the definition-time found set. The `<mutex>` root
is the same rule, for a read-only header included after the directive (r3). The
fix is Slip's: treat a route through a directive the plan pairs as an `OrdUdir`
route, not a pin to the fixed holder's side, and ask Kiln's session whether the
found set survives the projection. If the session cannot answer that for a
dependent operator row, that is a Kiln row.

Class B, by pin class (entities pinned, last-round census `pinned_by_class`,
first sub-reason):

| pins | class | owner |
|---|---|---|
| 319 | `kiln_qualifier_unstable` | Kiln mostly. From the k166-o3 sample: g6 out-of-line mover definition (~30%), q2-q5, g1 (WP-5160), g13. The q1 wrap share (Slip) is what -185 targets. It is merged here: round-1 `qualifier_unstable` sites are 369, against 528 in the k166-o3 run (-166 on -183, same O1 Kiln, no -185). |
| 141 | `stay_not_honoured` | Slip (wrap refusals; main 210) |
| 108 | `kiln_qualifier_glues` | Kiln: q6/q7 `check_root_boundary` |
| 65 | `projection_directive_edit` | Slip pre-refusal (k166 g10/g11 shapes) |
| 50 | `contested` | Slip: C-1 spelling not consistent across observers (main 5) |
| 37 | `kiln_no_evidence` | Kiln: r4 block directive, g14, O1 leftovers |
| 33 | `anchor_unnamed` | Slip (main 24) |
| 32 | `kiln_dependent_name` 9, `member_specialization` 7, `unsupported_form` 7, `gcc_portability` 4, `landing_earlier_in_expansion` 4, `hidden_entity` 1 | Kiln |
| 8 | `directive_visibility_unknown`, `found_split`, `macro_body` | Slip |

On main, the same class B is 563 pins: 272 `admit_image_lookup_failed` (the
spell.rs view that C-1 deletes) and 210 `stay_not_honoured`. C-1 replaces main's
272 view pins with about 500 Kiln-reason pins plus 45 extra contested pins.
Today it is a net loss of about 230 pinned entities, and the per-round drip and
`pin none` blockers come on top of that.

## (4) Honest read: does C-1 have a path to the 90s on lib/Support?

Not on its own. C-1 only acts on class B. If every spelling pin were cured and
nothing else changed, the root attribution leaves about 1184 seeds (A + C + D +
E + F), which is about 58% moved at best. The earlier measurement-only bypass
(pins 564 -> 211, 49%) agrees with that ceiling. Main's structure is the same:
its biggest single stayer class is A (832), not pins.

A path to the 90s exists only in combination:

1. **A (Slip, independent of C-1, the largest lever).** About 800 stayers rooted
   at two dependent-operator sites. It applies to main today, and should lift
   main from 33% toward 55-60%. I recommend measuring it first. A
   measurement-only probe (do not seed a found candidate whose route goes
   through a directive the plan pairs) is small, and the hub can run it on main.
2. **C (Kiln WP-5133 + Slip C-4), already in flight.** About 230.
3. **B: C-1 plus the Kiln spelling rows.** About 980. C-1 can only produce a plan
   once its new blockers are gone: g1/WP-5160 (the drip and 2 `pin none`), g13
   (9 `pin none`), and the per-observer ladder consistency (`divergent` /
   `contested`, Slip). Then g6, q2-q7 and r4 (Kiln) for the bulk of the 319 +
   108 + 37 Kiln pins, and Slip's `stay_not_honoured`, `projection_directive_edit`
   and `anchor_unnamed` (about 240).

With A + B + C, the attributed remainder is about 106 seeds (D + E + F), which
would put the slice in the 90s. Single-parent attribution flatters that number,
because a stayer freed from one root may still be held by another. So treat the
90s as reachable only with all three, and ~75-85% as the realistic outcome if
one of B's Kiln rows stalls. Without A, the C-1 line tops out in the 50s.

## Kiln requests (minimal repros)

- **r4** (`r4-block-directive-no-evidence`): a block-scope `using namespace other;`
  of an unrelated namespace makes every spelling of a mover in its block
  `NoEvidence` (`with_split_segments`). New.
- **g13** (`probes/k166-repros/g13-using-declaration-head`): `QualifierUnstable`
  on a name found through a using-declaration of a staying entity in a split
  namespace. It still reproduces at d57459ef4. 9 `pin none` sites block the plan.
  If not yet filed, it is needed for C-1 to produce any plan.
- **g1** (`probes/k166-repros/g1-split-nominee-directive`): WP-5160
  (`ext/wp-5160`, open). It still reproduces at d57459ef4. It drives the pin drip
  (r1) and 2 `pin none` sites.

## Slip-owned (no Kiln input needed)

- r2/r3: class A, holds.rs/fold.rs ordinary seeds through a paired global
  directive.
- C-1 ladder consistency across observers (`divergent` 21 `pin none` sites in
  round 1, contested pins 50 vs 5).
- r1 pin choice: a refusal on a split nominee's spelling is not cured by pinning
  members. Pinning only drains the nominee, and the site should go `pin none`
  (or wait for the Kiln answer) instead of dripping movers every round.
