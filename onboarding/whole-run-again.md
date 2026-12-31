# A further run over a whole code base: what to set, what to watch, what to bring back

For a code base on which one pass of [up-front.md](up-front.md) over **every** command already ran to its end
and left a list. This file is the next such run, with the tool of v0.16. It is a **measurement** again: do not
resolve its list. Everything of [up-front.md](up-front.md) holds ("Rules", "A whole code base: measure first",
"The report"); this file adds what is particular to the second run and repeats nothing else.

The commit that brought this file changes no source of the tool: a build of v0.16 is the build to use. Pull
for the file and the script (`git pull --ff-only`), and do not rebuild.

## What this run can show, and what it cannot

It **cannot publish**: the causes of the table at the end are still in the tool, and one refused reader stops
the publication. What it can show, and what the last run could not:

- how many readers are accepted once the two largest causes are out of the way (a weak reference of the
  standard library, and a read-only namespace that has an unnamed namespace of its own);
- whether the run now takes its later judgments, and what they add;
- the causes that the two large ones hid: every reader that was refused for one of them has had no real
  verdict yet.

## Before the start: five settings

**1. The weak references of the standard library's thread header.** With libstdc++ 13 on a C library older
than glibc 2.34, the header behind `<mutex>`, `<thread>`, `<memory>` and others declares weak references to
the thread functions. The front end cannot yet give a digest for them (`digest_unknown`, with the word
`SymbolNameString`), so every reader that includes such a header is refused. One macro makes the header
write none. Put it into the commands **that Slip reads**, not into the build:

```bash
python3 "$K/mkdb.py" db-b.json db-c.json /path/to/g++ --add=-D_GLIBCXX_GTHREAD_USE_WEAK=0
```

`--add` is new in the script. It puts the word into every command and repeats none that is there. Use
`db-c.json` in every command below. Check it on the machine of the run:

```bash
echo '#include <mutex>' | /path/to/g++ -std=gnu++23 -E -x c++ - | grep -c weakref                               # more than 0
echo '#include <mutex>' | /path/to/g++ -std=gnu++23 -D_GLIBCXX_GTHREAD_USE_WEAK=0 -E -x c++ - | grep -c weakref # 0
```

If the first line prints 0 too, this machine's library writes none, and the setting changes nothing. What the
setting means: Slip then judges the units with the library's other way of asking whether threads are in
use, in the library's own inline functions. Your code and the patch are the same; the patch is built and
tested with the real commands. It is a way around a defect of the tool: count it apart in the report, as
"The report" (4) says. It goes when the front end's cure is in a version of this branch.

**2. Leave out a unit that had no verdict.** If the last run's summary had a reader under `no_verdict`
(its verify record says `unverifiable`, `pre-image: its digests are not those of the map shard`), take its
command out of `db-c.json`. In v0.16 one such reader still ends the search after the first judgment: the
summary then says `judged_control` `judgments 1` and `forward_stop` `nothing_to_propose`, and no later
judgment is taken. The cure (such a reader refuses itself and no other) is in work for the next version.

**3. The steps file.** One line, and the stays that are truly yours:

```text
waive-class name-text "the logs may show the new names"
```

Without it every reader whose only change is a name's text (`__PRETTY_FUNCTION__`, a type's name at run
time) is a conflict of its own. Keep a `stay` line only for what has to keep the old root. **Take no line
from the last run's `steps.proposed`**: a `stay` proposed for a gap hides the gap, and this run is there to
count gaps.

**4. The options.** The command of Step 1 of [up-front.md](up-front.md) with `--db db-c.json`,
`--judge-rounds 3`, a **new** `OUT` with a new `--store`, and `/usr/bin/time -v` in front. No
`--closed-world` and no `--max-rounds` (both are gone; a command that passes one is refused). `-j` and
`--memory` as in the last run, unless its log had workers stopped at the budget (`killed: resident size`):
then more `--memory`, or a smaller `-j`.

**5. Room.** The store grows with each further judgment: have free about three times the size of the last
run's store. Keep the last run's output until you have its counts; it is not needed after.

## Two short checks before the long run

They take minutes and can save the hours of a run that repeats the old result.

**A. One unit.** Make a database with ONE command out of `db-c.json`: a unit that the last run refused with
`SymbolNameString`. Run the pass on it with the options of the long run and a scratch `OUT`. Whatever else
its list has, it must have **no** item with `SymbolNameString`. If it has one, the macro did not reach the
command that Slip reads: look at `arguments` of that entry.

**B. The small programs.** If you kept minimized programs of the last run's causes, run each on this build
with setting 1. Expect the column "In v0.16" of the table at the end: a cause marked *gone* publishes or
ends with another cause; a cause marked *left* gives the same item as before. **Report first** any program
that fails in a new way, and any published patch that does not compile.

## While it runs

Read "While it runs" in [up-front.md](up-front.md) for the lines. Particular to this run:

- **After `[judgment 1] done`**, do Steps 1 and 2 of [after-first-verify.md](after-first-verify.md) from a
  second shell (read-only; the run goes on). Keep the output: it is the one comparison with the last run
  that is like for like, since that run took one judgment.
- **The one reason to stop early**: Step 2 shows that most refused readers are still refused for an unknown
  digest, as in the last run. Then setting 1 did not take: stop with SIGTERM (never SIGKILL the top
  process), repeat check A, start again. For any other result let the run end by itself: **a stopped pass
  leaves no list**.
- **Expect `fold 2` and `judgment 2`, and perhaps a third.** Each judgment is a whole verify step, so plan
  for up to three times the verify time of the last run; `--judge-rounds 3` is what bounds it. If the run
  goes from `judgment 1` to `list` at once, look in the summary for a reader under `no_verdict` (setting 2):
  the result is still a good measurement of one judgment; report it and name no unit.
- **Memory**: the size of the top process is in every progress line. Lines with `read in this process` or
  `killed: resident size` cost time only: count them by cause, as up-front.md says.

## What to bring back

Counts and Slip's own words only, as "The report" in [up-front.md](up-front.md) says, in this order:

1. The output of `counts.py` with `--summary`, `--conflicts` and `--run-times`; the `/usr/bin/time -v`
   lines for time and largest size; the size of the store.
2. The output of Steps 1 and 2 of after-first-verify.md, taken after the first judgment.
3. **How many judgments** the run took, and `judged_control stop` and `forward_stop`. For each judgment
   after the first: how many readers changed from refused to accepted (Step 2 of after-first-verify.md
   again at the end, with the number of the last verify in place of the first, gives the last judgment).
4. **Refused readers by cause**, each reader under its first cause, with the words of the table below:
   the digest's reason for `digest_unknown`, the word of a refusal by the front end, the reason of each
   `opening_not_written`, the class of the first error of an image that does not parse. For a cause of
   the table: **the count alone**, no new program.
5. **Every cause that is not in the table**: the count, and a minimized standalone program as "A gap is a
   defect of the tool" says. These are worth the most.
6. What stays, by rule: the last command of Step 4 of after-first-verify.md (a count for each rule word).
7. The list by itself: items, roots, items by label (`conflict`, `gap`), roots with and without a proposed
   line; and whether one cause shows as many items where one would do.
8. Every place where this file was wrong or unclear, with the form that worked.

## The causes this version knows

"In v0.16": *gone* = the small program of the shape publishes on this build; *left* = the same item as
before. Measured on small programs with g++ 13 at `gnu++23`, the digest as the judge.

| What the list or the log says | The shape | In v0.16 |
|---|---|---|
| `digest_unknown`, `SymbolNameString` | a weak reference to a symbol that is not declared (the standard library's thread header, C library older than glibc 2.34) | *gone with setting 1*; left without it |
| `digest_unknown`, the front end refuses the plan: `StayInUnnamedNamespace` | (a) a read-only namespace under the old root that has an unnamed namespace of its own, used from owned code | *gone* |
| the same words | (b) an OWNED unnamed namespace with something in it that stays by a rule: a C function that is only declared there, a relative using-directive | *left* |
| `digest_unknown`, `RefersToUnkeyable(Unsupported)` | a signature that names an index sequence of a dependent length | *left* |
| `digest_unknown`, `RefersToUnkeyable(UnnamedClass)` | a function or an initializer that uses a class without a name | *left* |
| `digest_different`, `equal in core but for position` | a function with an `asm` statement | *left* |
| `digest_unknown`, `InvalidRetainedSpecialization` | a specialization that is kept, in a namespace given as a stay | *left* |
| `Changed`, at a template argument | a name made into a string by a macro and used as a template argument | *left* |
| `opening_not_written`, `unkeyed_unit` | a reopened namespace with a using-directive through which a function of another namespace is found; also a namespace that is split between a part that stays and a part that moves | *left* |
| `opening_not_written`, `macro_body` | an owned macro whose body writes a using-directive or declarations into an opening | *left* |
| `opening_not_written`, `stay_not_honoured` | a read-only macro that writes moving and staying things into an owned opening; a C-linkage block with a function that is only declared | *left* |
| the image does not parse: `use of undeclared identifier`, at a macro | a qualified name that starts a continuation line of a macro's body | *left* |
| the image does not parse: `no member named … in namespace`, at a macro | a macro whose qualified name is split between its body and an argument | *left* |
| the image does not parse: `expected namespace name` | a `using namespace` of the old root in a block, where everything of the root that the unit sees moves | *left* |
| the image does not parse: `use of undeclared identifier`, a relative name through an object-like macro | | *gone* |
| the image does not parse, at the target of a namespace alias | a relative target that names a namespace that stays | *gone* |
| the image does not parse, at a plain call in a template | a dependent call that finds a function that stays | *gone* |
| a reader without a verdict; `judgments 1` | see setting 2 | *left*: leave the unit out |

A cause marked *left* is known and has its work. Its count in your run decides its order: that is why the
counts of (4) matter more than new programs for them.
