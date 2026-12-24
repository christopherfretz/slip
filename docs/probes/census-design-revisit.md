# The start-up census: design revisit, 2026-12-23

## 0. Decision

1. **Two instruments, one question each** (alternative (c), with the roles fixed).
   - **The census (Slip over front-end facts) answers: how many units does the rule
     refuse.** It calls the rule's own function, so for that question it is exact by
     construction. A program where a compiler starts something else is a finding
     about the *rule* (a limit), not a wrong count.
   - **A cross-check on the user's object files answers: what does their g++
     start.** A small script over `nm` output of the existing build; no front end.
     Joined with the census per unit it gives the rule's error on *their* code, in
     both directions, as numbers instead of our list of limits.
2. **The object script goes to the user first, alone**, as soon as it has run on
   LLVM. It needs no Slip build and no round on the rule. Its three counts bracket
   the truth under g++ (§3); at either extreme they decide the default already.
3. **The rework changes** (§6): the `used` member is cured in Slip from the front
   end's attribute fact (as ordered); the census writes one line per read unit;
   the script and its join are added; the texts name open classes instead of "four
   kinds"; the class "in any case" is no longer called certain.
4. **The count may go before the front end's `USED` mark is fixed**, given item 3's
   text change and the join, whose cell "census `any_case`, no guard in the object"
   bounds that defect on their code.
5. **Review bar** (§4). Blocking: the census differs from the rule; a front-end
   fact differs from clang *and* moves a measured count; a privacy leak; an
   unexplained cell of the LLVM join. A new program where g++ or clang does more
   or less than the front end's facts say is one line in an open class, no round.

## 1. Why three rounds did not converge

The reviewer compares the rule with the object code of three compilers. The front
end models clang and never g++, so the set "g++ defines or starts a variable that
the front end does not" has no end. Each round found new members, and the texts
answered by counting kinds, which the next round refuted. The order redesign
already ruled this set a stated limit of the gate, to be measured against g++ and
not widened by rules from the text; the census was held to a stricter bar than the
gate it measures. A second kind of finding stays first rank: the front end differs
from **clang** (the variable named only in a template body that nothing
instantiates). That is a front-end defect, fixed there.

## 2. Why not the other alternatives

**(b) Object files alone.** Compiled here (§8). What holds: an instantiated
variable of external linkage that g++ starts (dynamic initializer, or registered
destructor) has a defined guard symbol `_ZGV<variable>`, at -O0 and -O2 alike; one
with a constant value has none. Function-local statics are `_ZGVZ...`. A guard
whose demangled variable has `<` is instantiated; an ordinary inline variable has a
guard without `<`; an explicit specialization has none. g++ slim LTO objects still
list the guard. It sees what the front end cannot: the `used` member and the
`typeid` operand have a guard with g++, none with clang. What it cannot do:

- **"At least two start-up actions."** g++ puts every unguarded initializer in one
  `_GLOBAL__sub_I_*`, which is also there when the only action is a guarded one.
  Objects give a bracket, not the rule.
- **Internal linkage has no guard**: a template in an unnamed namespace, a
  template argument of internal linkage (`Reg<LocalType>::r`, self-registration in
  a source file), a `const` or `static` variable template. They show as a local
  data symbol with `<` beside an initialization function, constant or not.
- Corners of the optimizer: `std::atomic<int> a[4];` has an initialization
  function at -O0, none at -O2; an empty `constructor` function is dropped at -O2.
- **It does not say what Slip's rule will refuse.** On LLVM 448 of 456 refused
  units are refused for undeclared constants, which no object shows.

**(a) alone**: a number whose error on the user's code nobody can state, and a
review with no end. **(d)**: no date, and the front end's list has the same clang
view, so it cures no g++-only case.

**Cost of (c)**: about half a day for the implementer; one run on our host (LLVM compiled
with g++ 13 to objects, no link, then the join); for the user one more command of
seconds to minutes.

## 3. The cross-check

Per object, from `nm --defined-only` and `c++filt`: `tg` = guards of instantiated
variables (`_ZGV`, not `_ZGVZ`, `<` in the name); `og` = other guards outside
functions; `internal` = local data symbols (`b`, `d`) with `<` in the demangled
name, not `_ZZ*`, `_ZT*`, `_ZG*`; `initfn` = a `_GLOBAL__sub_I_*`, `_GLOBAL__I_*`
or `__tls_init`.

Alone it prints counts over the objects found: **low** (`tg >= 1` and
`tg + og >= 2`), **mid** (`tg >= 1`), **wide** (mid, or `initfn` and
`internal >= 1`), objects missing, objects unreadable (slim LTO without the
plugin: "run again with `NM=gcc-nm`"; under LTO wide equals mid and says so).

Joined with the census's line per unit, over the units both read:

| cell | meaning |
|---|---|
| census: an instantiated variable starts by running; g++: `tg >= 1` | agree |
| census yes, g++ no | too high: the `USED` defect, the optimizer, internal linkage |
| census no, g++ yes; the census has an undeclared instantiated constant | g++ runs a constant: here the strict treatment of constants earns its price |
| census no, g++ yes; the census has nothing | only g++ instantiates: the rule's leak under GCC |
| per census reason, how many have `tg >= 1` | which refusals the compiler confirms |
| **confirmed**: `tg >= 1` and (`tg + og >= 2` or the census has another start by running) | best single estimate of gated units under their g++ |

## 4. The acceptance bar

**Blocking:**

1. The census differs from the rule: a unit counted that `why(s, s)` does not
   refuse or the reverse, a wrong reason class, a FAILED unit counted as read,
   numbers that do not add up. The test that cannot tell `EarlyStatic` from
   `Constant` is of this kind.
2. A front-end fact that differs from **clang at the same level** and moves a
   measured count: any unit of the class "in any case" on LLVM, or more than 1 % of
   LLVM's refused units. Below that: filed with the front end, one line.
3. A name of the user's code above `NAMES FROM YOUR CODE`, or in the script's
   output.
4. On the LLVM join (our host, g++ 13 objects): a cell of §3 with units that no named
   class explains (all of a cell up to 30 units, else a sample of 30).
5. The `used` member: it is the self-registration idiom, and the cure is a
   declared attribute.

**One line in an open class, no round:** g++ defines or starts what the front
end's instantiated set lacks (class "only a compiler instantiates"; measured by
the cell "census no, g++ yes, nothing"); a compiler runs or folds a constant
differently (class "undeclared constants", counted apart); an effect of the
optimization level.

**Is "a new rare miss is low" sound?** For an under-count, yes: it cannot make the
rule look dearer than it is, so it cannot turn the default off wrongly; it makes
the rule leak, and the user sees that in the cell "census no, g++ yes". As a
blanket, no. Two kinds can flip the decision:

- **An over-count in the class "in any case"** (the front end differs from clang).
  It pushes toward "off by default". Seen in the cell "census `any_case`, no
  guard". Hence blocking rule 2.
- **One variable of a library header counted in every unit.** C++23 with libstdc++
  13 reads far more of the library than LLVM's C++17, and one such name moves
  thousands of units. Seen in the first line under `NAMES FROM YOUR CODE` for the
  constants class; the class "in any case" has no such line, so the summary gets
  one number more (§6, item 4). Before hand-over: one census of the lib/Support
  slice forced to C++23 with the headers of libstdc++ 13, beside the C++17 figure.

"Rare" is judged from a cell of the join, never again from generated programs.

## 5. The two findings asked about

- **`used` member: cure in Slip.** Not a front-end defect: clang does not start it,
  and the front end follows clang. It is a declared attribute on a member of a
  class that the front end did instantiate; nothing of C++ is emulated. Stated:
  with clang the count is too high there.
- **Variable named only in a template body that nothing instantiates: the front
  end, not Slip.** Deciding in Slip whether a body is instantiated is
  instantiation done twice. Until the fix: a test pinned as a known limit; "in any
  case" described as "refused whatever the constants do". LLVM has no unit in that
  class, so there the defect adds none to it. Its share of the 448 stays
  unmeasured: the join cannot separate it, since nearly all units of that class
  have no guard anyway. After the fix: move the pin, run LLVM again, give the
  difference; ask the user for a second run only if their number sits near a
  threshold of §7.
- clang starting a variable named by a constexpr function template in a default
  template argument differs from clang: filed with the front end, one line. The
  rest of the round are lines of the open class.

## 6. Instructions for the implementer (pasteable)

1. **`used`.** In `slip_digest::start_up`, a variable outside a function whose
   origin is instantiated and not declared elsewhere counts as required also when
   `ast.inherited_attr(d, AttrKind::USED)` is `Some` (the front end's call; it
   walks the instantiation chain; do not read attribute lists yourself for this).
   With a definition nothing else changes; without one: `Init::Runs`, `By::Runs`.
   Permanent tests: the two CRTP programs of the review (in the class with
   `inline`; defined outside the class), a variable template with the attribute,
   and a member with the attribute in a class template that nothing instantiates
   (does not start).
2. **Tests.** The test that passes for both `EarlyStatic` and `Constant` also
   asserts `Variable::init` and the unit's reason class. The other review programs
   become permanent tests named `known_limit_*`, asserting what the rule says
   **today**, with what g++ 13, g++ 14 and clang++ 19 do in the comment.
3. **One line per read unit**: `starts.jsonl` with `file`, `object` (the output of
   the command resolved against its directory, from Slip's own reader of the
   command; `null` without one), `inst_runs`, `inst_undeclared`, `other_runs`,
   `other_undeclared` (counts of `starts` by `instantiated` and `by`; a function
   counts as running), `reason` (`null` when not refused). `units.jsonl` stays.
4. **One number more in the summary**, after the wider readings: of the units
   refused in any case, how many have an instantiated start whose pattern is
   declared outside every directory that holds a main file of the database.
5. **The script** `scripts/census-objects.py`: Python 3, standard library only;
   runs `$NM` (default `nm`) `--defined-only` and `c++filt`; the rules of §3 to the
   letter; `--objects-from <compile_commands.json>` alone (reads `directory` and
   `output`, or the `-o` of `arguments`; `command` split with `shlex`), and
   `--census <out>` to join with `starts.jsonl`. It prints counts only. The
   classification is one pure function over `nm` text, tested on recorded g++ 13
   text (no compiler in the test) for: dynamic member; constant member; constant
   with a destructor; ordinary inline variables; `thread_local` member; `used`
   CRTP; variable templates; template in an unnamed namespace; `const` variable
   template; local type as argument; explicit instantiation; explicit
   specialization; function-local static in a template; slim LTO.
6. **Texts** (`summary.txt`, specification, how-to): the count is "the units the
   rule refuses", not "what starts"; no number of kinds anywhere, but two open
   classes with examples ("only a compiler instantiates": too low, mostly with
   GCC; "a compiler finds or runs a constant otherwise": both ways) and the one
   known defect (template body: too high, also in "in any case"); the how-to gets
   §7 and the script's command.
7. Nothing else: no rule from the look of an initializer, and no new case for a
   review program other than item 1.

For the next review: items 1 to 6 and the bar of §4. A program where a compiler
and the front end's facts differ is reported as one line with its class; it is a
finding only under blocking rules 1 to 5.

## 7. What the user is told

> You get two numbers from two tools. The census says how many of your files
> Slip's start-up rule would refuse to rewrite without your word, if the rule were
> on. The object check says in how many files your own g++ really runs start-up
> code for a variable made from a template, the only thing the rule is about.
> Neither is exact. The census is usually too high: most refusals are "only
> because of constants", values that Slip cannot yet show your compiler computes
> before the program starts. It can be too low where g++ makes a variable that
> Slip's reader does not. The object check cannot see such variables when they are
> private to one file, so its middle number can be too low and its wide number too
> high. Our advice: if the census's total is at most about 1 % of your files, the
> rule is on by default and you accept the listed files once. If g++'s low number
> is above about 5 %, no rule of this kind is cheap for you: off by default,
> accepted per run. In between, two cells of the joined table decide: files where
> g++ starts something and the census saw nothing (the rule leaks; we fix that
> before you rely on it), and files refused only for constants where g++ starts
> nothing (we stop refusing those by default). Send back the first eight numbers
> of `summary.txt`, the wider readings and the number under them, every line the
> script prints, the commit, and whether the first name under `NAMES FROM YOUR
> CODE` is yours or a library's. None of it holds a name.

## 8. Checked, and not checked

**Compiled here** (21 programs; g++ 13.3, g++ 14.2, clang++ 19.1; -O0 and -O2;
C++17 or C++20; aarch64): all of §2 (b), each guard and no-guard case named there,
the `used` member and the `typeid` operand (guard with g++ only), the variable
named only in an uninstantiated template (no guard, all three), `const
std::string_view names[] = {"a", "b"};` (initialization function with g++ at both
levels, none with clang), g++ 13 slim LTO through `nm` and `gcc-nm-13`. A
prototype of §3 gave the expected class for all 21 objects.

**Read, not run:** the rule and the census at the head of the rework; the front
end's `inherited_attr`.

**Not checked:** x86_64 objects and vendor builds of GCC 13 (reasoned from the
ABI, which names the symbols alike); GCC 16; how wide the bracket is on real code
(the LLVM run gives it); whether Slip's reader exposes a command's output path as
item 3 assumes; the thresholds of §7 (advice, not measured); the full findings of
the three rounds, not readable from here (summary and round 3 test file used).
