# WP-799, design note

Base: WP-794's branch c47f86e2d6 with WP-798 dcbb60e1eb. [C] = read in the code. [R] = run on small programs or on the 12-unit sample.
[N] = from notes or a run report. Unmarked = decided or proposed.
State 2026-12-25 03:30: parts 1, 2, 5 (as section 56) and the rows, list and flag are BUILT (wip/799-state); the contract as built is
`spec/landed/migrate/WP-799.md` there. Part 6's text rule is now PR #496's, except `__PRETTY_FUNCTION__` (section 55).

## 1. Which reader is accepted
A changed derived row, and an undecided row that differs or stands on one side only, no longer refuse a reader by themselves. The reader is
accepted only if the second judge compiled it in this run for this image, found it equal and saw something with a moved name in it, and
every differing row is released by part 2. Not compiled, no answer, a difference, or an open world (`--open-world`) refuses. So does any other finding.
**Where.** `outcome.rs::equal_undecided`, `run/migration.rs::migration_equal_undecided`, `publication.rs::Verdict::accept`, `second.rs::settle_undecided`.
Not taken over from the trial: `strict_patterns: false`, its bar on uninstantiated sites, and its reader of demangled names.

## 2. The class of a differing row: by its SITE
The site is the function in which the lookup, deduction or match happened, from the front end's record (`subst_attempt_places`, all key kinds,
successful matches too [C]). A place that is another key is followed to the outer key's places, with the same rule. An own reader of these
places answers only "where"; `attempts.rs::feeds` stays as it is.

| Class | Condition | Result |
|---|---|---|
| (a) | the reader compiles the site's function | released by the comparison: the reader's whole compiled code is equal |
| (b1) | it does not, and no unit of the database does | released and listed |
| (b2) | it does not, another reader does | released and listed; compared there |
| (c) | no site, or an unknown answer | **held**, the row and the reason named |

- **Compiled or not:** the emission record first (`kiln_abi::emission`), then the use record. `Always` = compiled. `OnUse` = compiled if used.
  "Not used" alone is not enough: a member function defined in a .cpp is compiled without a use in it [R].
- A use may be recorded too generously. So (a) never says more than "the reader's compiled code is equal".
- **No place, or places marked incomplete for any reason but `UnrecordedSelection`: (c), held.**
- **Further places may exist** (front end, WP-6645). Once a partial specialization is instantiated, a later use that needs its match can have no
  place, with that mark or without any: an explicit instantiation, an ADL call that finds a friend in it, a deduction against the class. So every
  row whose chain of places goes through a match of a partial specialization is put into its class by the places it lists and **marked** in the list
  and in the store. The kind is in the record (`SubstKind::PartialMatch`); a row with the mark `UnrecordedSelection` is marked too. Closed world:
  released as its class says, because the release rests on the reader's whole compiled code being equal, not on the site. `--open-world` or the
  hold flag: held. Readers with such rows are counted apart by name, with the number of rows. A satisfaction and a default argument used
  in two functions do list both [R]; the front end's spec says so for alias and non-type parameter as well [C].
- **Main's own rule for a failed attempt on one side** also trusts the listed places. The condition that carries it is `attempt_proven`: every unit
  that differs must be a failed attempt, so a match that turns from failed to successful is never excused [C]. Tried (`failed-attempts/`; clang++ 19
  and g++ 13, C++17 and 23): the first five programs all carry the mark `unrecorded-selection`, so main refuses the attempt for the mark and they do
  not ask the question. Only a use by member access hides the mark, and only a place that selects a function proves anything. With `s.same()` as the
  only listed place beside a missing one: two programs whose value changes when moved by hand (explicit instantiation, call by ADL) are refused in
  8 of 8 runs, two whose match fails in both images are accepted in 8 of 8 [R]. No wrong program was found; that is not a proof.
- **A class made from a template as the site: its own listed class**, released in a closed world when the reader's whole compiled code is equal, held
  with the flag and in an open world, never merged into (a). Reason, inferred from the contract of the comparison (the reader's whole output with the
  command's flags is equal, and the image compiles): a constant of the class either reaches emitted code, then the comparison sees it, or it does not,
  then the program cannot see it. 14 forms run: the 8 where the value reaches the program differ in 32 of 32 builds, the 6 where it cannot are equal [R].
  This does not rest on the length exception.
- A variable or namespace scope as the site: held. A static data member of a template is a variable too: a right program is lost there, pinned.
- An own declaration of the reader (`indeterminate`) whose recorded part differs or that stands in one image only refuses before the comparison (the
  brief's rule 3); a `derived_indeterminate` row that differs goes to it (the brief's (ii)).
- `consteval` functions and functions emitted elsewhere count as not compiled.
- Several places: the row takes the weakest class among them.
- One flag holds (b1) and (b2) as well. A differing row in compiled code is never released as (b).
- **List:** file, line, entity, kind of row, class; a count line in the summary.

130 of the 15,093 rows of the 9 released readers of the 104-unit run differ or stand on one side [N]. How they fall on the classes: count prepared, not run.
Sample, one reader, 4 such rows [R]: 2 in (a), 2 of a using-directive that the older nomination rule clears.

## 3. A kept name in a reader that no edit reaches
Not asked: such a reader reads the base program byte for byte. The code is WP-798's.

## 4. Counts
Per judged image, by name and per standard (C++17, 20, 23): **decided by the records alone** (an upper bound), **accepted with equal undecided
rows**, **accepted only by the comparison**, **held**. They add up to the readers. The third is split by the classes of part 2.

**Why "upper bound".** The front end's certificate says that a row's record is complete. In a sample of 24 of one family 15 were false [N]:
a requirement that needs a complete type, or a class's definition read through a variable, a default argument, a base or a static member
(`default_delete`, `basic_string_view`, `_Bit_iterator`, `hash<int>`). The cure comes after the pin move.
**So the comparison decides and the certificate only counts:**
- readers that verify accepts are compared too, and a difference refuses them [C];
- "the same only on trust" is accepted today for a reader that verify accepts [C]. Part 6 closes this: unproven trust refuses every reader;
- records alone still decide where nothing is compared: the old loop, `--records-only`, `--allow-not-compiled`;
- **limit:** a falsely certified row in code that this reader does not compile is neither seen by the comparison nor listed, since it does not differ.

## 5. The store
Section 56 `differing_rows`: per differing row the unit keys of the places' holders, their marks, or the reason why there is none (54 went to
#496 with the texts, 45 stays untouched). Section 55: the digest of each function-name text. No digest changes. An unknown
section is refused [C], so an old store is never read as "nothing there".
The use record is on in every verify walk with ladders: +0.39 % instructions [R]. It is in the cache key and in the stored snapshot (tested).
A silent skip beside this: `slip_cli/src/transform/apply.rs`, about line 585, `unwrap_or_default` on a shard's record. It counts only for a report.

## 6. Changed texts
**Rule, all readers.** A changed text in compiled code is accepted only if verify accepted the same pair as a stringised argument in the same
outermost function (a lambda belongs to the function around it). Each accepted text is used once. A hand-written literal is never accepted.
**Which function a piece of assembly is** comes from the front end's symbol, not from demangled names. For clang the front end's names agreed
169 of 169, for g++ 13 124 of 167, at C++23 [R]. Lambdas (both compilers) and constrained templates (g++) need a query that is requested;
until then they are held, and no reader of mangled or demangled names in Slip fills the gap. How many right readers this holds on the 104-unit run and
on the C++23 closure is counted and goes with the request.
**In which function a text is:** clang with its passes off [C]; g++ with the command's own flags plus `-fdump-tree-lower=<file>`, whose assembly
was the same byte for byte (13.3, 14.2) [R]. If the second compile's assembly differs, held. Own commit. Before it is done: the right readers
it holds on the C++23 closure (g++ prints some texts twice), and one try with GCC 16.1.
**`__PRETTY_FUNCTION__`:** pairs from section 55, used like those of `#`. For g++ in templates the spelling differs from the front end's: accepted
only if verify has a changed function name there and both dumps declare the text as that function's name. Own commit.

## 7. Named limits, one test each
1. What no command compiles can change, and the run publishes it: (b1), (b2), and the falsely certified rows of part 4. In spec and `--help`.
2. A structured binding at namespace scope is refused by the comparison and published by main: a loss, stated as a limit. **Counted from the ownership rows of kept
   stores [R]: 0** in the C++23 closure (491 files), three stores of the IR library slice (277 files each) and three smaller ones; a control
   program gives 2. So: a limit with a test.
3. A changed text in a namespace-scope initialiser is refused.
4. Refused texts: a symbol not known, printed twice, only in optimised code.
5. A program that acts on a proven text, or on its function's name, is published although its value changes (verify's stated limit).
6. Failed lookups stay out.

## 8. Tests and order
The brief's seven, at C++17, 20, 23 with g++ 13 and clang 19, engine and ladders, values by running. Also: a row per class of part 2; **a wrong
twin with one specialization used in two functions, the second (cached) use in the function whose code changes: refused**; the three programs with a missing place
(row marked; the default publishes only with equal code; the hold flag holds), and the ADL one with the missing call in a function whose code
changes: refused; a satisfaction checked inside a partial specialization: marked; an ordinary function in
a .cpp that nobody calls, with a differing row: judged by the code, never released as not used, and its twin with internal linkage; a differing row with every
other mark: held; unproven trust in a reader that verify accepts: refused; `string_two_functions` in both forms; each limit. One mutant per condition.
**Before the submit:** the library slice against the base, engine and ladders, with movers, counts, held readers by reason, wrong 0; readers lost to
the closed trust path; store growth.
**Commits:** merge WP-798; section 54; places and classes; text rule; section 55; g++ dump; g++ function names; rows, list and flag; counts; spec and
help. The text rule precedes the release of rows, so no commit publishes `string_two_functions` unproven.

## 9. What the nine programs of the failed-attempt question do now (engine, closed world, C++17 and 23) [R]
adl, member (with and without the member access) and adl-only: the comparison refuses, the constant 0 became 7. value, size (with explicit
instantiation; five forms): a direct `changed` row refuses before it. fails, fails-same: right and refused, a place in a variable's initialiser:
a loss. fails-only, fails-adl: published, 0 and 0. No program was published wrong.

## 10. For #496: the reason for a symbol that is not read names the wrong cause
`emitted/compare.rs`, `unknown`: "the entity map does not tell whether it moved" also stands for a symbol that c++filt does not read (`read.starts_with("_Z")`)
and that holds both roots (`names.rs`, `doubtful`). Proposed for that case: "the name of the symbol cannot be read, and it holds both namespaces".
The file and the test that pins the text (`wp713_known_loss_a_symbol_that_the_demangler_does_not_read`) are #496's; WP-799 leaves them. That test's
symbol holds one root only, so it needs either its own text or the present one. Numbers [read from the stored r.json of the 104 source-side commands]:
without optimisation 87 symbols, 65 different, 26 files; with optimisation 0. An upper bound: a file is held only if it is compiled a second time without
optimisation (a changed text) and the moved part of the symbol does move.

## 11. Decided 2026-12-25: section 55 (`__PRETTY_FUNCTION__`) is not built
Neither in WP-799 nor in #496. The number 55 stays reserved. This replaces what parts 5, 6 and 8 say of it.
The limit text (what no command compiles) goes into the spec and the PR text only: no help text for the hidden command, no new sentence in the output.

## 12. Review of the product diff, 2026-12-25: an own undecided declaration has to be equal
`outcome.rs` accepted an own declaration (`indeterminate`) whose open units differ in both images, and with it a closed unit that differs beside an
open one. It now has to be `same_undecided`, as before WP-799. No test fell. Whole programs [run], looser binary against
the stricter one (g++ 13 and clang++ 19, C++23, engine, closed world): 202 programs whose own functions have an array with a variable bound or a
tag in an attribute, 404 runs. 8 runs are of programs that do not compile. In the other 396 the reader has undecided rows of its own;
160 publish, 236 are held, and outcome and reason are the same with both binaries. 0 published wrong. So no right program is known that needs the
looser form. What this does not show: in none of these programs did an own undecided row differ between the images; a, b and c are unit tests only.
An earlier run (406 runs) proves nothing here, its undecided rows were all of templates.
