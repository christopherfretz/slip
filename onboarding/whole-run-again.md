# A further run over a whole code base: what to set, what to watch, what to bring back

For a code base on which a pass of [up-front.md](up-front.md) over **every** command already ran. This file
is the next such run, with the tool of **v0.18 or later** (what v0.19 to v0.23 add, and what v0.23 cures, is in the [README](README.md)). Everything of [up-front.md](up-front.md) holds ("Rules",
"A whole code base: measure first", "The report"); this file adds what is particular to this run and
repeats nothing else.

**Rebuild first** ("Updates" in the [README](README.md): the front end's revision changed), and use a new
output folder with a new `--store`. A store of an older version opens without an error, but nothing in it
is used again: leave it where it is until you have its counts, then remove it.

## What this run can show

The run of v0.16 could not end: after its second judgment a few readers were worse, the search built one
whole image for each step of the round, and it had to be stopped without a list. **That is cured**: a round
that makes readers worse is now the last, and the run ends by itself with its list. Also new: every
judgment leaves its own list in the rounds folder, so nothing is lost if a run is stopped all the same.

Most of the causes that the last list named are cured (the table at the end). So this run shows:

- whether the run now ends by itself, after how many judgments and in what time;
- how many readers are accepted with those causes gone, and how many images still do not parse;
- the causes that are left and those that the cured ones hid. **It can publish only if none is left**; on a
  code base of this size expect a list, far shorter than the last in roots.

The run is a measurement first. Its list is then resolved as Step 3 of up-front.md says: a `rename` where
two things would share a name, an edit of the source by hand (its own commit, logged) where the tool lacks
the edit, a `stay` only for what has to keep the old root. An item that says `step: none, a gap of the
tool` is reported, not resolved.

## Before the start: what changed against the last run

**1. The macro against the standard library's weak references is no longer needed.** The front end now
digests a weak reference to a name that is not declared (libstdc++ 13's thread header on a C library older
than glibc 2.34). Use the database **without** `-D_GLIBCXX_GTHREAD_USE_WEAK=0` (`db-b.json` of the first
look), so that Slip judges the commands as the build has them. Check A below decides it in minutes. If a
reader is still refused with `SymbolNameString`, that is a finding: report the item's words, and use the
database with the macro for this run, counted apart as before.

**2. Leave no unit out.** A reader without a verdict no longer ends the search. It refuses itself, the
others are judged on, and the list has one item for it (`gap unattributed (no_verdict)`). Nothing is
published while one is left. Put the unit that the last run left out back in, and report whether it has a
verdict now.

**3. The steps file**, as before: `waive-class name-text "…"`, and the `stay` lines that are truly yours.
Take no line from an older `steps.proposed`.

**4. The options**: the command of Step 1 of [up-front.md](up-front.md), `--judge-rounds 3`, a new `OUT`,
`/usr/bin/time -v` in front. `-j` and `--memory` as in the last run. No option is new, removed or renamed
in this version, and no default changed. **Do not start the run under a hard limit of virtual memory**
(`ulimit -v`): every worker then ends with exit 125 (`slip-mem-limit: … cannot modify limit`) and the run
with `fold_error`. No limit, or a soft one, works; `--memory` is the bound to use.

**5. Room.** The store grows with each judgment, about as before per judgment; the hundreds of images of
the last run's stopped search are no longer built. Have free about three times the size of the store that
the last run had after its first judgment.

## Two short checks before the long run

**A. One unit.** A database with ONE command: a unit that an older run refused with `SymbolNameString`,
**without** the macro. Run the pass on it with the options of the long run and a scratch `OUT`. Its list
must have no item with `SymbolNameString`.

**B. The small programs.** Run the minimized programs of the last run's causes on this build (no macro).
Expect the column "In v0.18" of the table at the end: a cause marked *gone* publishes or ends with another
cause; a cause marked *left* gives an item at the same place. **Report first** any program that fails in a
new way, and any published patch that does not compile.

## While it runs

Read "While it runs" in [up-front.md](up-front.md) for the lines. Particular to this run:

- **After each `[judgment <k>] done`** the log has `list of judgment <k>: <n> items, <s> s, <path>`. From
  a second shell (read-only; the run goes on): `python3 "$K/counts.py" --conflicts
  "$OUT/rounds/conflicts.judgment-<k>.json"`, and keep the output. Judgment 1 is the like-for-like
  comparison with the last run. Step 2 of [after-first-verify.md](after-first-verify.md) now says the
  same; its older command counts the records, which do not decide under the digest.
- **Expect the run to end by itself.** After a judgment the log says either `projection <k> of <n>` (one
  image of a short series, where one step at fault can be named) or `readers worse: <w>, gained <g>, round
  of <n> steps, ends on …` (the end: the list follows). With `--judge-rounds 3` there are at most three
  judgments. **If the log shows `projection <k> of <n>` with an `<n>` in the hundreds**, that is a defect:
  let it run for 30 minutes, then stop it with SIGTERM and report the line; the lists of the judgments are
  in the rounds folder.
- **A stopped run**: keep `conflicts.judgment-*.json` of the rounds folder (the highest and those below);
  the next run with that folder removes them.
- **Memory**: the size of the top process is in every progress line. The verify workers keep less than
  before (each holds only its own reader's rows). Send the largest worker's size and the top process's.

## What to bring back

Counts and Slip's own words only, as "The report" in [up-front.md](up-front.md) says, in this order:

1. The output of `counts.py` with `--summary`, `--conflicts` and `--run-times`; the `/usr/bin/time -v`
   lines; the size of the store.
2. `counts.py --conflicts` on the list of **each** judgment. That gives, per judgment: readers accepted,
   not parsed, refused, without a verdict.
3. **How the run ended**: how many judgments, `judged_control stop` (`published`, `conflicts`,
   `readers_worse`, `budget_exhausted`), the head line `why the search stopped: …` of `conflicts.txt` with
   every name replaced, and the time from the last judgment's end to the run's end.
4. **If readers got worse** (`conflicts got_worse …` in the output of `counts.py`; `got worse:` in the
   text): how many, how many gained, the steps of the round; and for two or three of those readers the
   lines of the text under `got worse:` with every name replaced by its kind (a class, a function, a
   macro): the place's form is what is needed. If you can, one minimized program.
5. **Refused readers by cause**: `conflicts digest_reason …`, `conflicts digest_reason_readers …`,
   `conflicts gap_of_the_tool …`, `conflicts kind …` say it in counts. For a cause of the table: the count
   alone. For the class `other` of a reason: the reason's words, names replaced.
6. **Every cause that is not in the table**: the count, and a minimized standalone program as "A gap is a
   defect of the tool" says. These are worth the most.
7. **The stays that hold others**: the `stay_spreads` items at the top of the list: how many roots, how
   many followers (`census stay_roots_total`, `census stay_followers_total`), and for the five largest the
   rule, the arm and the kinds of tie, by count.
8. `released_by_digest readers` and `rows` (readers that an equal digest accepted over a differing record
   that has no place), and the list by itself: items, roots, `items_without_a_step`.
9. Every place where this file was wrong or unclear, with the form that worked.

## The causes, in v0.18

*gone* = the small program of the shape publishes on this build; *left* = an item as before, with what to
do. Measured on 148 small programs with g++ 13 at `gnu++23`, the digest as the judge: no published image
was wrong, and none failed in a new way.

| What the older list or log said | The shape | In v0.18 |
|---|---|---|
| `digest_unknown`, `SymbolNameString` | a weak reference to a name that is not declared (the standard library's thread header) | *gone*, without the macro. Left: a weak reference to an alias of the unit or to a mangled name |
| `digest_unknown`, `StayInUnnamedNamespace` | a read-only namespace with an unnamed namespace of its own; an owned unnamed namespace with something that stays by a rule; braces that a macro writes in an included list file | *gone* |
| `digest_unknown`, `RefersToUnkeyable(Unsupported)` | a signature that names an index sequence of a dependent length | *gone*. Left: `__type_pack_element`, `__integer_pack` in a signature |
| `digest_unknown`, `RefersToUnkeyable(UnnamedClass)` | a class without a name, named by its first variable | *gone*. Left: where the unnamed class is the first to declare another class |
| `digest_different`, `equal in core but for position` | a function with an `asm` statement, empty or one that the move only shifts | *gone* (v0.20). Left: an `asm` operand that is its own line number |
| `gap unattributed (no_verdict)`, in every run | a constant array whose value two parses of one unit recorded with types that differ in `const` | *gone* (v0.20) |
| a wall of record rows, or `each reader accepts what it reads, and the image as a whole is refused` | a line of an included list file that one unit reads twice, as in two class bodies | *gone* (v0.21). Left: one more reading of the line in the unit that finds a member of its own class |
| `digest_unknown`, `InvalidRetainedSpecialization` | a kept specialization in an unnamed namespace that stays with its template | *gone*. It cannot stay when its template moves |
| `opening_not_written`, `unkeyed_unit` | a reopened namespace with a using-directive or a `static_assert` | *gone* |
| `opening_not_written`, `macro_body` | an owned macro whose body writes declarations into an opening | *gone* for file-local declarations and for a list file's braces. Left: a macro that writes an external-linkage function, with a `stay` policy beside it |
| `opening_not_written`, `stay_not_honoured` | a read-only macro that writes file-local things into an owned opening; a C-linkage block with a function that is only declared | *gone* |
| the image does not parse, at a macro: `use of undeclared identifier` | a qualified name that starts a continuation line of a macro's body, or follows a line splice | *gone*, also where the macro is used inside the namespace that moves: the name is proposed with the new root and the judgment decides. Where another unit makes that name a string through the same macro (`#`), the string changes with it and is listed (`accepted_spelled_text`). Left: a unit in which the macro's body itself makes the name a string proposes nothing for it (an item at the use) |
| the image does not parse: `expected namespace name` | `using namespace` of the old root, at file scope or in a function, where what the unit sees of the root moves | *gone*. At file scope in the first judgment, also where the directive finds something of the destination through a using-declaration of the old root; in a function in the second judgment. Left, rare: the old root holds a read-only using-directive and a use found through it cannot be written out (a literal operator): an item at the use, cured by writing the use qualified by hand |
| the image does not parse, at a relative name through a macro, at the target of a namespace alias, at a plain call in a template | | *gone* (as in v0.16) |
| a base class or a dependent call `::old::…` in an owned macro's body | | *gone* |
| a reader without a verdict ended the search | | *gone*: see (2) above |
| the search did not end after readers got worse | | *gone*: the run ends with its list (`readers_worse`) |
| eight items for one entry of a shared list file | a list file read through different macros, where one needs the qualified name and another declares or pastes it | one item now, `place_read_two_ways`: edit the macro or the entry by hand |
| the image does not parse: `no member named … in namespace`, at a macro | a macro whose qualified name is split between its body and an argument (the head in the body, the rest from the argument) | *left*. **By hand, before the run**: write the name whole in one place (the whole name in the argument, or a fully rooted name in the body), its own commit, logged |
| a split or a comment inside a qualified name in a macro (`old::⏎app::f`) | | *left*, refused as `comment_in_name`. **By hand**: write the name on one line |
| `conflict collision/binding (denotes_other)` | a class that a header forward-declares in the old root while the destination has one of that name | *left*, and it is yours: a real collision. `rename`, or `stay` for what must keep the old root |
| `digest_different`, a type differs | a name made into a string by a macro, where the string's length is part of a type (`char[<n>]`) | *left*, and it is yours to declare: the program changes with the name's length |
| a class that a node-list macro names, under `slip rename` | | expect `site_refused` at the pasted places: edit the macro's users by hand |

A cause marked *left* is known. Its count in your run decides its order: that is why the counts of (5)
matter more than new programs for them.
