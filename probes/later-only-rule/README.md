# "Later only": a trial of a rule for concept checks that `slip verify` leaves undecided

A concept check with a failed lookup is not decided today: one row `substitution/row-unresolved` stays, and it keeps the file from being accepted.
The rule tried here decides such a check when the front end certifies its record, **or** when the only names it did not account for stand in a
later requirement than the one that failed, or behind a false conjunct at namespace scope. It accepts wrong images on its own, and only a second check finds them.

## What is decided

- The rule is **"later only", together with the comparison of the code that the project's own compiler makes. Never without that comparison.**
- It waits for a front end that has WP-6247, WP-6254 and WP-5834. The front end tried here (01fd3a0b2a) lost certificates that the older one gave.
- One real closure run comes before the PR. The closure figures below that say "computed" are not a run.
- The comparison covers readers that are verified strictly too.
- A reader that needed the rule is not counted under the label "strict". It is a label, not a gate.
- The column "stop" (every skipped name is written down and accepted) is out: it accepts 72 of 188 wrong runs of `stop.jsonl`.

## What the PR must have

1. **The comparison.** For every reader that this rule accepts: compile it before and after with the project's compiler and flags, and compare the code
   with the moved names mapped. **It must cover readers that are verified strictly too**: `beside-plain-nope-sm-wrong` is accepted strictly. The trial
   compared at -O0 and -O2 and found every wrong image that a column accepted. That tool is not on this branch.
2. **The front-end condition.** The pin has the three work packages, and the number of checks that 69eb598d4f certifies and the new pin does not is
   about 0 (`closure/lost_dumps.py`, `lost.py`). The front end says of each skipped name whether it lies in a later requirement. `rule.patch` guesses
   that from the source text (`zz_places`, `zz_semicolon`), which a product must not do.
3. **The closure run** (`closure/run.sh`), with the comparison run on the readers it accepts.
4. The programs here, and the four pairs below on a false conjunct, as tests, C++20 and C++23. The wrong ones of `gxx-goes-on.jsonl` that verify accepts today stay "known wrong" there.
   `beside-plain-nope-sm-wrong` is a named test: verify accepts it with the rule, and the comparison refuses it.

"Later" means: at or behind the start of the requirement after the failed one, never reached by an evaluation. These count as unknown, and the check
stays undecided: a name inside a lambda, a pack expansion, a failed parameter, a friend or a member of a templated class, a constraint with macro text,
and a check done in steps. `rule.patch` tests only the macro text of these; none of the places it allowed in the closure was one of the others.

## Results

A run is one program at one standard. Accepted means verified strictly or by outcome. Front end 01fd3a0b2a, libstdc++ 13, `g++-13` in the command.
"Wrong" means that the program's value changes with g++ 13 or clang 19. Runs that one compiler does not build are left out (9).

| programs | runs | none | outcome | stop | later-text | **later** | later-and-or |
|---|---|---|---|---|---|---|---|
| `stop.jsonl`, wrong | 188 | 2 | 2 | 72 | 2 | **2** | 2 |
| `stop.jsonl`, right | 300 | 38 | 50 | 146 | 118 | **118** | 122 |
| `after-the-stop.jsonl`, wrong | 8 | 0 | 0 | 6 | 0 | **0** | 0 |
| `after-the-stop.jsonl`, right | 2 | 0 | 0 | 2 | 0 | **0** | 2 |
| `other-forms.jsonl`, wrong | 176 | 0 | 2 | 22 | 2 | **2** | 2 |
| `other-forms.jsonl`, right | 80 | 0 | 32 | 32 | 32 | **32** | 32 |
| `inner.jsonl`, wrong | 136 | 0 | 0 | 0 | 0 | **0** | 0 |
| `inner.jsonl`, right | 152 | 0 | 12 | 12 | 12 | **12** | 12 |
| `gxx-goes-on.jsonl`, wrong | 24 | 10 | 10 | 22 | 10 | **12** | 10 |
| `gxx-goes-on.jsonl`, right | 24 | 10 | 10 | 22 | 10 | **12** | 10 |
| `standard-library-uses.jsonl`, right | 52 | 22 | 22 | 22 | 22 | **22** | 22 |

- The two wrong runs in `stop.jsonl` are `start/rest/noexcept-ret`: accepted with no rule at all, and wrong with clang 19 only.
- The two wrong runs in `other-forms.jsonl` are `beside-plain-nope-sm-wrong`: wrong with g++ 13 and clang 19, and accepted **strictly** by every column
  but `none`. The comparison finds them.
- `stop`, `later-text` and `later-and-or` refuse both twins of `kiln-goes-on`. That comes from how the trial writes the position, not from a judgment.
  On every other program `later-text` and `later` agree.

### Where g++ goes on and the front end stops (`gxx-goes-on.jsonl`)

Wrong twins, C++20 and C++23. Value before and after: 7 and 50 with g++ 13, 14 and 16; 7 and 7 with clang 19 and 22. The right twins get the same answers.

| program | what fails or differs first | older front end, outcome | none | outcome | **later** |
|---|---|---|---|---|---|
| `callee-class`, `-ref`, `-memptr`, `-sizeof`, `-sizeof-ref` | member call on a missing member; g++ goes on into the arguments | accepted | refused | refused | **refused** |
| `alignof-fn`, `-compound`, `-type`, `nested-alignof` | g++ accepts `alignof` of a function type | accepted | accepted | accepted | **accepted** |
| `kiln-goes-on` | the front end stops where g++ goes on | accepted | accepted | accepted | **accepted** |
| `new-negative` | g++ accepts `new int[sizeof(T) - 5]` | refused | refused | refused | **accepted** |
| `nested-new` | the same in a nested concept | accepted | refused | refused | **refused** |

So the older front end (69eb598d4f) certifies the `callee-*` checks wrongly, and "later" newly accepts `new-negative`. Nothing in the records tells
the wrong twin from the right one. Only the comparison does.

### The right side of `||` (`or-in-a-constraint.jsonl`)

g++ 13, 14, 16 and clang 19, 22 agree, C++20 and C++23: behind a satisfied left side of `||` between constraints nothing is substituted (7 and 7). In
one atomic constraint, `bool(A || B)`, both sides are (7 and 50). `later-and-or` allows names behind `&&` and `||` too; it is for information.

### Behind a false conjunct

Value after the move (7 before) with g++ 13, g++ 16.1 and clang 22, reported by the front end's own programs and not run in this trial:

| where the clause stands | g++ 13 | g++ 16.1 | clang 22 |
|---|---|---|---|
| a template at namespace scope | 7 | 7 | 7 |
| a member of a class template | 50 | 50 | 7 |
| a friend in a class template | 50 | 50 | 7 |
| a template template parameter of a class template | 7 | 50 | 50 |

So the compilers agree at namespace scope only, and the front end gives the word `conjunct-after-unsatisfied` only there. The other three stay `unknown`.

- **The rule treats `conjunct-after-unsatisfied` as `later-requirement`:** the same word and the same position on both sides, and only together with the
  comparison. `rule.patch` does not do this in the column `later`, only in `later-and-or`, and that one does not look at the scope.
- `disjunct-after-satisfied` stays `unknown`.
- Both words exist already in 69eb598d4f. The four pairs of programs come on a public branch of the front end and become tests of the rule.

### Closure of a large code base (LLVM, C++23, 369 readers that are not verified strictly)

One image: a move that is finished and correct as far as known. Both runs refuse a file for a failed row, or for a changed row of its own.

| column | front end | accepted by outcome, as run | **computed**, if every check that 69eb598d4f certifies were certified again |
|---|---|---|---|
| outcome | 69eb598d4f | 3 | |
| outcome | 01fd3a0b2a | 0 | 224 |
| later-text | 01fd3a0b2a | 2 | 255 |
| **later** | 01fd3a0b2a | **2** | **255** |
| later-and-or | 01fd3a0b2a | 2 | 255 |

- The computed figures need the rule that an unchanged string literal in a macro is accepted, for 4 (224) and 6 (255) of the files.
- What makes them too high: a check that shows only after the one before it is decided; the `callee-*` checks that 69eb598d4f certifies wrongly; and
  readers that the comparison refuses. The comparison was not run on any of these files.
- The other 114 files are held by checks of `concepts:186` (69 files), `iterator_concepts.h:260` (68), `concepts:317` (47), `compare:461` (11) and four
  places with one file each. A file can have several.
- Lost certificates: `compare:529` holds 364 of the 369 files on the newer front end, and `iterator_concepts.h:109`, `:518`, `:525`, `:533` and
  `concepts:186` hold 360 each.
- **`later-and-or` is not to be built.** It decides 2850 checks more (counted once per file) and accepts no file more.
- `later-text` decided 1807 checks that `later` leaves unknown. That changes no file.

## Open

- What a real run gives, and how many of the accepted readers the comparison refuses.
- Checks that are unsatisfied, have an unaccounted name and no certificate, but no failed row, are accepted by outcome today, without this rule. On
  69eb598d4f **every one of the 369 files has at least one: 51901 checks counted once per file, 4 to 530 in a file, 142 in the middle.** Most frequent
  places: a miss without a place (24664 checks, 365 files), `ostream:774` `<<` (6660, 257), `iterator_concepts.h:524` and `:531` `iterator_category`
  (5729 each, 368), `string_view:166` and `:168` (2053 each, 368), `iterator_concepts.h:111` `iter_move` (1706, 358), `:295`, `:296` and `:200`
  (about 1185 each, 360). **Four files have a record that is known to be inconsistent**, and their counts can be too low: the front end's own
  check of its records ("written-reference ranges") stops the dump, on 69eb598d4f and on 01fd3a0b2a. Without the dump the same rows are used unchecked.
  `lib/Support/Path.cpp` at `Unix/Path.inc:109:17`; `lib/IR/PassTimingInfo.cpp` and `lib/IR/PassInstrumentation.cpp` at `FunctionExtras.h:364:7` (a key
  without a place, read as incomplete); `lib/IR/PassManager.cpp` at `ilist_node.h:46:63` and `:213:7`. Slip has no special case for these places.
- Whole headers of libstdc++ 13 and 16.1: no column gained one on this front end.

## The patches

All three apply to main d4052d6cd6. They are a measurement, not a draft of the product: names with `zz`, positions read from text, no tests.

- `rule.patch` with `front-end.patch`: for the submodule `kiln` at 01fd3a0b2a. `front-end.patch` only makes Slip build there (it also turns the
  schema hash check off).
- `rule-first-run.patch`: alone, for the pinned 69eb598d4f; columns `none` and `outcome` only.

Build the `slip` binary as usual. The environment variable `ZZ_MUT` is the switch:

| column | `ZZ_MUT` | a failed lookup is decided when |
|---|---|---|
| none | `0` | never (as main) |
| outcome | `co` | the front end certifies the check; the position of the name is written |
| stop | `cos` | also when only skipped names are missing; they are written down |
| later-text | `cosl` | as `stop`, if each skipped name stands behind a `;` after the failed one |
| **later** | `cotl` | as `later-text`, and the same holds for every check it relies on; macro text is unknown |
| later-and-or | `cotlm` | as `later`, and also behind `&&` and `\|\|` |

Other letters: `v` writes the recorded facts of the failed lookup too; `y` and `Y` are throwaway variants of how a namespace is written. `ZZ_PLACES=<file>`
appends every skipped name (main file, check, template offset, file, failed offset, offset, reason, allowed or not).

## The scripts

- `run.py`: values and answers for the programs. `SLIP=<slip> python3 run.py out.jsonl programs/*.jsonl [--only REGEX]`. It names each answer that
  differs from the stored one.
- `lost.py <old kiln++> <new kiln++> programs/standard-library-uses.jsonl <name...>`: checks that lost their certificate, by concept.
- `closure/lost_dumps.py <old dump> <new dump>`: the same for two dumps of any file, with the skipped names behind each. A dump is the output of
  `kiln++ <flags> -fsyntax-only -fkiln-written-ref-keys -fkiln-dump-written-refs <file>`.
- `closure/run.sh`: one closure verification of a finished image under one column.
- `closure/causes.py <slip> <store> <out.json>`: which checks hold each reader.
- `closure/reach.py <old report.json> <causes.json...>`: the "computed" figures.
- `closure/count_unaccounted.py <kiln++> <database> <report.json> <out.json>`: the count under "Open".

A line of `programs/*.jsonl` has `dep` (the read-only header `d.h`), `before` and `after` (`m.cpp`, the struct moves from `legacy` to `acme`), `values`
(before and after, by standard and compiler) and `answers` (by standard and column). `pin none` and `pin outcome` are the first run on 69eb598d4f.
Thirteen more forms, each with a wrong twin, are on the branch `probes/undecided-checks`.
