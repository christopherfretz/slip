# What the joint trial tool has that main has not

First version, 2026-12-24 22:30. Main is `66f9e9b81c`.

The tool is one line of commits, for measuring only:

- `24e71df5af` (`wip/f7b-state`), read commit by commit for this table;
- the joint form on top of it: without `84ad8b9f5f`, with a front-end commit and
  WP-702 part B (`304478507449`). Its extra commits were read by their messages
  and file lists only.

How complete it is: every file under `crates/*/src` that differs between main
and `24e71df5af` (75 files) was put to a row by `git log` of that file. Four have
no commit of the tool: `subst.rs` and `subst/attempt.rs` changed in the merge
`ca66409262` itself (rows 7 and 9), `sweep/gate.rs` differs in a comment, and
`operands/ledger.rs` differs only because the tool lacks main's #487.

Words: **the 104-unit run** and **the 12-unit run** are runs on units of LLVM.
**The support run** is the published run of lib/Support with its closure (398
readers). A figure without a source is from a commit text or a run's own output.
**(?)** marks what was not verified. PR states are of 22:30.

## 1. The table

### Accepting readers (which image may be published)

| # | Commit | What it changes | What a run needs it for | To main by | State | Where the package differs |
|---|---|---|---|---|---|---|
| 1 | `771a211598`, part 1 | Both judges of `migrate run` ask for the closed-world comparison (`strict_patterns: false`) | Without it no definition whose found set changed is accepted | WP-730, #476, on WP-710, #465 | #465 pushed, hosted checks running; #476 in rework, waits for it | Refuses more: a reader that needs the premise is `provisional` while another reader was not compared, and no image with one is published. The tool drops every acceptance by outcome in that case (row 6) |
| 2 | `771a211598`, part 2 | The premise covers templates of read-only files, not owned ones alone | Read-only ADT templates gain the moved operators: about 1,900 changed rows, 85 to 97 of 104 readers refused without it | WP-730, #476 | in rework | The same rule. #476 also lists each changed lookup that no instantiation uses; the tool lists nothing |
| 3 | `771a211598`, part 3 | At a staying site a candidate may be gained as well as lost | The same readers as row 2: there the operators arrive | WP-730, #476 | in rework | The same rule, tried only where the open-world rules refuse. #476 keeps a lost last template name before C++20 refused |
| 4 | `61db4def8c`, `55fc584a52` | The operators of a range-for are a found set like the others | Range-for in read-only templates; share of the readers not counted apart (?) | WP-730, #476 | in rework | Refuses more: a loop whose selection rows are not complete stays strict |
| 5 | `69bf20804a` | A `static_assert` in a class is paired with itself when its found set changed | Two read-only headers with comparisons in assertions stay refused otherwise | WP-782, `wip/782-state` `d04854cfa0` | **parked**, no PR | Refuses more: two assertions with one text in a class |
| 6 | `24e71df5af` (joint: `90ed87cdb7`) | A reader that verify accepts by itself gets no stays because another reader is rejected | With row 1 alone, one unparsed reader puts all others on the list of what must stay | WP-730, #476 (`provisional`) | in rework | Not needed on main today: both judges are strict there. Needed the moment row 1 lands, and #476 has it. The package publishes nothing beside a provisional reader; the tool should not either, since the unparsed reader itself is refused (?) |
| 7 | in the merge `ca66409262` (`outcome.rs`, `run.rs`, `subst.rs`) | A reader is accepted when all that speaks against it is undecided rows that are equal in both images | 371 to 374 of 398 readers of the support run are accepted by this alone. Without it nothing publishes | WP-794, `wip/794-state` `4a54d0e038`, on WP-713, #496 | in progress; #496 open, hosted red on ARM test texts | **Refuses more**: only when the reader's own compiler emitted the same for both images in this run. The tool asks nobody and is known to publish wrong programs (7 becomes 50 with g++) |
| 8 | `9fdc3f7c56` | A removed and added directive pair that verify has cleared may stand beside the rows of row 7 | 92 of 104 readers stopped at such a pair in one judgment | WP-794 | planned there; not seen in its commits (?) | Refuses more, as row 7 |
| 9 | in the merge `ca66409262` (`subst/attempt.rs`) | In the record of a failed substitution, the namespaces that arguments bring are written from the view of the entity that brings them | 6 of 9 readers left in one lib/Support image with the destination opened | **NONE** (WP-690, #462, closed unmerged; WP-765 parked) | none | This form is known to be wrong: it accepts 110 wrong ones of 458 hand-made images, and a program goes from 7 to 50 with all three compilers |
| 10 | `84ad8b9f5f` | A changed row of an instantiated body does not refuse a reader | 63 of the 66 readers rejected in the 104-unit run have such a row at `Hashing.h:366`; without it 93 of 104 would be accepted (computed) | WP-796 cures that row at its cause; this commit goes nowhere | in progress; the joint tool has left the commit out | **Refuses more**: the row disappears, the rule stays. The commit publishes wrong programs, see `trait` in section 2 |
| 11 | front-end commit `98e0a8b98a` on its `trial/wp-6501` (joint tool only) | The using-declaration of an instantiated body keeps the names that the template's own one found | As row 10 | WP-796 with a pin move to the front end's WP-6501 | in progress; the front-end commit is not reviewed | Same, once the pin has it. Known limit there: images of module declarations |

### What stays, and what is tried next

| # | Commit | What it changes | What a run needs it for | To main by | State | Where the package differs |
|---|---|---|---|---|---|---|
| 12 | `ebbe45d941` ... `774a9ed8b8` | A mover whose opening is not written stays before the first image is judged | Otherwise the first images are refused for text that the plan knew it could not write | WP-726, #477 | rework pushed, hosted checks running | The PR's later rule for types found by argument-dependent lookup leaves it again (now WP-795, a draft). The tool never had it |
| 13 | in the merge `ca66409262` (`refused_name`) | When the plan refused a name in a macro body, what that name refers to stays | Used for 1 unit in a 12-unit run of the older tool, 0 in the newer ones | WP-787, `wip/787-state` `9f761a1df5`, on #477 | in progress | Tried earlier (before the units around an error) and holds only the units around the error |
| 14 | in the merge `ca66409262` (`refused_opening`) | When nothing else is named, what stands in a refused opening of a rejected reader's files stays | The older tool used it for 71 units in the 12-unit run, 36 in one file alone and 5 in another. The newer tool: 0 in the same runs, since row 17 | **NONE** | none | WP-787 leaves it out on purpose. #477 takes most of its cases before the first image (?) |
| 15 | `fba8f64cff`, `ce387af823` | A refuted name of something that stays is offered its full spelling next | Small programs: 70 runs, 52 publish, none wrong. No count on LLVM | WP-777, rule 1, `wip/777-state-2` `57855149d4` | **parked** | Not finished, so not compared |
| 16 | `b6a7da9c3b` | What a refuted place named before the edits stays first | A type in a dependency's hook that finds a function by its arguments. No use counted in the runs read here (?) | WP-702 part B, `wip/702` `3044785074` (joint tool has it), and WP-787 | in progress | Another method: WP-702 joins the record of the failed lookup with the source. It holds one side of the lookup, the tool the whole unit (?) |
| 17 | `711033fd23` | A name in a macro body ends where its `##` chain ends, also when an argument is empty | Token names built with an empty argument: 33 stays instead of 48 at one plan of an LLVM run | WP-788, `wip/788-state` `41208a9ffc` | **blocked** on a pin with `paste_chain` (front end's WP-6405) | The same product code |
| 18 | `2e25fa8be0` ... `46f6b755a9` (12 commits) | A refuted edit is not written again, and the original texts have one last trial | 57 refused edits of one file came back in the next plan | WP-779, #492 | in review | The same commits |
| 19 | in the merge `ca66409262` (`no_session_offer`) | Where the destination is already open in a unit, the full spelling is offered for a name in a macro body or a declarator that the plan refuses | Only when the destination has an opening. Small programs: 33 of 33 publish with it and a hold rule, 27 with the hold rule alone. On lib/Support it was never measured by itself | **NONE** (part of WP-755, `wip/755-kept-lookups`, parked) | none | - |

### Planning and records

| # | Commit | What it changes | What a run needs it for | To main by | State | Where the package differs |
|---|---|---|---|---|---|---|
| 20 | `68f350d776` ... `9f0297ffa7` | The declarations of a C function stay in one namespace, and a call keeps its default argument | On main 47 of 192 programs are published wrong; 25 are right with it, 15 give nothing, 7 stay wrong | WP-622, #453 | **parked** | The same commits |
| 21 | `44b8bc9f76` ... `bf5772a6d6` | A class may move although a dependency declares its friend | Such classes stay on main, with all that is tied to them | WP-718, #466, on #453 | **parked** | The PR has later commits: a third namespace, and a global name that a macro of the dependency writes |
| 22 | `e37e7f03d4` | A using-declaration that a read-only macro writes belongs to the namespace around it | Unit tests that use such a macro of a test library | WP-783, #491 | rework pushed, hosted checks running | Refuses more: only a declaration at namespace scope. A kept directive is not cured there (row 8) |
| 23 | front-end pin `b82272cbc0` | Two trial commits: the route of a friend declared again, and `paste_chain` | Row 17; a friend-only function defined by its qualified name | front end's WP-6391 and WP-6405, then a pin move | not on the front end's main | The trial leaves out the template form of the friend route |
| 24 | `3044785074` (joint tool only) | Of a lookup that the plan breaks, one side stays, not whole files | Types held by a dependency's hook; 30 of 30 small programs publish right, none wrong | WP-702 part B | in progress | The joint tool has the branch itself |
| 25 | `6dce7f19fc`; joint: `559337f174`, `6c5910e5f9`, `0f6803f03b`, `c5d72e9fb4` | Reports only: used memory, image of a judgment, rows per reader, accepted readers | Reading a run | none needed | - | - |
| 26 | not written | An answer for places that no reader gives (`site_unobserved`) | The 12-unit run ended with every reader accepted and nothing published, for 17 such places; 18 in the 104-unit run | **planned**, no package | planned | The places are unedited `std::move` and `std::forward`. The favoured cure asks every reader that reads the place; nothing is released |

## 2. The three parts of `771a211598`

All three are in #476. None needs a package of its own. The programs below have
one read-only header `dep/t.h` and two units; `uses.cpp` has the instantiation
and `plain.cpp` has none:

```cpp
// dep/w.h
namespace other { struct W {}; }
// dep/t.h, with NS = legacy ("lost") or NS = acme ("gained")
namespace NS {
template <class T> int operator%(T, int) { return 5; }
template <class T> int pick(T t) { return t % 1; }
}
// own.h, moves from legacy to acme
#include "dep/w.h"
namespace legacy {
struct K { int k = 0; };
inline int operator%(other::W, int) { return 11; }
}
#include "dep/t.h"
// uses.cpp
int uses() { return NS::pick(other::W()); }
// plain.cpp
int main() { return uses() + legacy::K().k; }
```

With the operator moved by hand, `lost` goes from 11 to 5 and `gained` from 5 to
11, with clang 19, g++ 13 and g++ 14 at C++17, C++20 and C++23 (compiled without
`K`, which changes nothing). `gained-right`
is `gained` with `pick(3)`: 0 before and after.

**Part 1, the premise is asked for.** The wrong twin is `gained` with `uses.cpp`
not compared: it does not parse in the image, has no pre-image, or is not in the
database. `plain.cpp` then has a changed definition and no evidence. In the first
two cases nothing may be published: #476 calls `plain.cpp` provisional, or ends
the premise for the run. In the third case the run cannot know, and the wrong
image is published. That is a stated limit of the closed world, pinned in #476;
`--open-world` refuses it. Not run here; #476 has tests of all three.

**Part 2, read-only text.** The wrong twin is `lost`. It must be refused for the
instantiation in `uses.cpp`.

**Part 3, a gain counts like a loss.** The wrong twin is `gained`. A second one
has no selection at all, only a decision (5 becomes 11, three compilers, C++17):

```cpp
// dep/t.h of "trait"
namespace acme {
template <class T, class = void> struct has { static constexpr int v = 5; };
template <class T>
struct has<T, decltype(void(T() % 1))> { static constexpr int v = 11; };
}
// uses.cpp
int uses() { return acme::has<other::W>::v; }
```

Run with the tool, judged engine, C++17:

| Program | With `84ad8b9f5f` | Without it, with the front-end patch |
|---|---|---|
| `lost` | nothing published | nothing published |
| `gained` | nothing published | nothing published |
| `gained-right` | published, right | published, right |
| `trait` | **published, 5 becomes 11** | nothing published |

`trait` ends the same way at C++23 with both builds.

### Why a gained candidate does not change what is called

There is an argument, and it rests on other rows than the one that is accepted.
The set at a definition says only what may be chosen. What is chosen is
decided at each instantiation, and three checks look there:

1. **The selections recorded with the definition.** The definition is accepted
   only if its relaxed digest is equal, and that has what each instantiation of
   the run selected. This refuses `lost` and `gained` (`Changed`).
2. **The row of the instantiation itself** (`DerivedChanged`). It has the body,
   the constants and the types, so it sees a gain that decides something and is
   not called. This alone refuses `trait`.
3. **What the attempt leaves behind.** A candidate that is considered and not
   selected can instantiate a class with a friend that a later lookup finds. The
   finding `side_effect_unplaced` refuses that; it is on main.

The second judge (WP-713) compares the emitted code after that. It is a check of
the result and not a part of this argument.

### Where nobody checks it

- **No instantiation in the run.** The gain is accepted on the closed world
  alone. #476 names each such lookup; the tool does not.
- **An instantiation in a unit outside the database.** The limit of part 1.
- **`84ad8b9f5f`.** It switches check 2 off. `trait` is the proof.
- **Row 7 without the second judge.** If an instantiation is undecided in both
  images and its rows are equal, checks 1 and 2 have no answer, and the tool
  accepts. WP-794 closes this for code that is emitted. For code that no command
  emits it is a stated limit there.
- **A range-for that Clang looks up again from the caller.** The front end
  records the selection of the definition alone. #476 pins it as known wrong (7
  becomes 3); g++ keeps the value, and it is wrong on main too.

So part 3 is sound only together with checks 1 and 2. **A package that has part
3 must not come with anything that sets `DerivedChanged` aside.**

## 3. Rows without a package, or parked

By what the runs lost without them, as far as that is known.

| Rank | Row | Known loss | Smallest package |
|---|---|---|---|
| 1 | 26 `site_unobserved` | The whole image, in the 12-unit run | Ask every reader that reads the place. Size not known |
| 2 | 17 macro name with `##` (blocked) | 15 more stays at one plan of an LLVM run | Nothing to write: the pin move, then WP-788 |
| 3 | 9 failed lookups | 6 of 9 readers left in one lib/Support image | No sound form is known. The smallest honest one: such a changed row passes only when the second judge found that reader equal. It needs WP-794, and a ruling, since WP-794 takes undecided rows only |
| 4 | 19 offered full spelling | Not measured alone. It matters only where the destination is already open | The offer without the rest of WP-755: two files of `slip_refactor`, judged engine only. First a count: how many names it is offered for in a run with an open destination |
| 5 | 15 full spelling of what stays (parked) | Not measured on LLVM | WP-777, rule 1 alone |
| 6 | 14 `refused_opening` | None seen in the newer tool | None. Remove it from the tool once and compare the stays |
| 7 | 5 `static_assert` members (parked) | Two read-only headers stay refused; readers not counted | WP-782, on #476 |
| 8 | 20 and 21, C functions and a dependency's friend (parked) | Row 20: programs published wrong on main. Row 21: a class that a dependency declares as a friend stays, with all that is tied to it. Neither counted in the 104-unit run | #453, then #466 |
| - | 25 reports | None | None |

## 4. Landing order

Independent lines can land side by side. Inside a line the order is fixed.

| Step | Package | Needs | Brings rows |
|---|---|---|---|
| A1 | WP-710, #465 | - | the closed world as the default |
| A2 | WP-730, #476 | A1 | 1, 2, 3, 4, 6 |
| A3 | WP-782 | A2 | 5 |
| B1 | WP-713, #496 | - | the second judge |
| B2 | WP-794 | B1 | 7, 8 |
| C1 | front end WP-6501, then its pin | - | 11 |
| C2 | WP-796 | C1 | 10 |
| D1 | WP-726, #477 | - (its base has landed) | 12 |
| D2 | WP-787 | D1 | 13 |
| D3 | WP-702 part B | -; shares test expectations with D1 and D2 | 24, 16 |
| D4 | WP-777, rule 1 | after D2 and D3, which hold what it would name (?) | 15 |
| E1 | front end WP-6405 and WP-6391, then their pin | - | 23 |
| E2 | WP-788 | E1 | 17 |
| F1 | WP-622, #453 | - | 20 |
| F2 | WP-718, #466 | F1 | 21 |
| G | WP-779, #492 | - | 18 |
| H | WP-783, #491 | - | 22 |

For the acceptance of a large run the lines A, B and C count together: with one
of them missing, most readers of the 104-unit run stay refused (rows 2, 7, 10).
C and E are both pin moves, so one pin with both saves a round.

## 5. Not verified

- Every "(?)" above.
- That `provisional` readers get no stay in every path of the engine: read in the
  code of #476, and #476 has a test, but it was not run here.
- Rows 13, 14 and 16: use was read from the summaries of a few runs, not of all.
- Whether the two changes to digests (rows 7 and 9) alter a figure of the support
  run: that run had both.
