# One pass and a list: a namespace migration resolved by steps

This procedure moves a component from `OLD` to `NEW`. Slip plans the move of everything at once and judges the
whole result. It then does one of two things. It publishes a patch in which every translation unit was accepted,
or it publishes nothing and writes a list of causes. You resolve the causes with steps that Slip carries out or
checks, and run again.

Status: v0.10, 2026-12-29. The tool is Slip's `main` branch: every unit in it was reviewed on its own. The loop
below was run as written on a small program with a populated destination (GCC 13, `-std=gnu++23`), and the
rename of Step 3 on a larger open-source code base built with `-DNDEBUG`. If a step is wrong for your code,
report the form that worked. For a first run over a whole code base, read
["A whole code base: measure first"](#a-whole-code-base-measure-first) before Step 1.

## Rules (they outrank every step)

1. **The pass reads. A rename writes.** `migrate run` writes only below `OUT`. `slip rename … --write` **edits
   the checkout**. [First look](first-look.md) was read-only throughout, this procedure is not. Work on a
   disposable copy or on a branch of your own, start with a clean `git status --short`, and commit after each
   rename that builds.
2. **Never edit the code by hand to empty the list.** Use the steps below. If only a hand edit helps, make it a
   commit of its own and report it.
3. **Nothing identifying leaves the machine.** The list, the steps files, the commands, the patch and the
   renames all hold names and paths. Do not push the working branch to a place that is more public than the
   code. Send only the output of `counts.py` and programs minimized as described under "A gap is a defect of the
   tool".
4. **Report problems as observed.** Do not patch Slip or its front end.
5. Stop a run with SIGTERM to the top `slip` process, never SIGKILL.

## Before you start

Do these parts of [first-look.md](first-look.md) first. They are not repeated here.

- "Decide first" and Steps 0 to 3: the component, `OLD`, `NEW`, the build of Slip, the database copy and the
  library check.
- Part A, and "Between A and B": the census and the reduced database `db-b.json`. A unit that does not parse
  stops the pass.
- The set-up of Part B: the compiler wrapper and the `compilers` array, the `ownership` array, and `S`, `K`,
  `ROOT`, `OUT`, `OLD`, `NEW`, `JOBS`. Use a **new** `OUT` outside the checkout. Use absolute paths.

You do not need the runs of Parts B and C. Two more settings:

```bash
owned=(--owned "$ROOT/component" --owned "$ROOT/tests")   # the --owned pairs of `ownership`, alone
touch "$OUT/steps"                                        # your steps file, empty at first
```

The database must cover every build in scope: `--closed-world` says so.

## Step 1: the one pass

```bash
export SLIP_HARNESS=1
unset SLIP_REQUAL_CENSUS SLIP_MUT_ADL SLIP_TRIAL_REACH_HOLDS
"$S" migrate run --db db-b.json --from "$OLD" --to "$NEW" \
  --closed-world --placement-assumptions --judged-control --max-rounds 12 \
  "${compilers[@]}" --relative-to "$ROOT" "${ownership[@]}" --unlisted-readonly \
  --steps "$OUT/steps" \
  --store "$OUT/store" --patch "$OUT/final.patch" --vfs "$OUT/vfs.json" --declared "$OUT/declared" \
  --rounds-dir "$OUT/rounds" --summary "$OUT/summary.json" -j "$JOBS" --memory 9G > "$OUT/migrate.log" 2>&1
echo "exit $?"
```

The differences from Part B of the first look:

- `--judge-rounds 2` is gone. The option still exists, with a default of 40. It limits how many alternative
  spellings and further plans the pass may judge. A small number gives a list that is less complete.
- `--steps` is new. It names the file with your decisions. `--policy` is the same option, so give one of them.
  An empty file decides nothing.
- `SLIP_TRIAL_REACH_HOLDS` is unset. It made Slip look for stays by itself. The one pass runs without it:
  what stays is what you declare.

Do not add `--publish-unconfirmed` or `--allow-not-compiled` to get past the list. They publish what was not
confirmed, and only the owner of the code can decide that.

| Exit status | Meaning |
|---|---|
| 0 | every translation unit was accepted. `final.patch` is written, or there was nothing to change |
| 1 | nothing is published. With `stop_reason` `conflicts` there is a list. With `pass_abandoned`, `incomplete_verification` or `fold_error` nothing was judged, and there is no list |
| 2 | the command line is wrong |
| 3 | an input cannot be used. A line of the steps file that is malformed, not applied or stale ends here too, with its line number |
| 4, 5 | published with units not compiled, or not confirmed. This needs one of the two options above |
| 70 | an internal error: report it |

After `conflicts`, `$OUT/rounds` holds four files:

| File | Is |
|---|---|
| `conflicts.txt` | the list to read |
| `conflicts.json` | the same with every field, for scripts |
| `steps.proposed` | one proposed line for each root cause that has one |
| `steps.next` | your steps file with the proposed lines added |

The next run removes these files first, so keep a copy of each round. A run that publishes leaves none of them.

```bash
N=1    # the number of this run
mkdir "$OUT/run$N"
cp "$OUT/rounds/conflicts.json" "$OUT/rounds/conflicts.txt" "$OUT/rounds/steps.proposed" \
   "$OUT/steps" "$OUT/summary.json" "$OUT/migrate.log" "$OUT/run$N/"
```

## Step 2: read the list

Begin with `conflicts.txt`. A few lines at the top give the entities, the translation units ("readers"), the
items by label and class, and who decided. Then come the items, roots first and those that block most readers
first. A line that starts with `>` is a step you can use.

**Count the roots, not the items.** The line `<n> conflict(s), <m> gap(s)` counts every item. An item with a
line `after <id>` is an error that may only follow from the item named, and it is labelled `gap` although
nothing is wrong with the tool: a collision of two classes, for example, brings one such item for every member
that only one of them has. They go when the root is resolved. `counts.py` prints the roots apart
(`root_label`, `root_class`). And count readers, not items: a reader that is refused without a named cause can
have one item for each of its rows, so a long list can be a single reader (`blocked_readers_distinct`).

**The label.** `conflict` means the code itself is in the way: the move gives two things one name, or makes a
name mean something else. Someone has to decide. `gap` means Slip could not write or could not prove something.
That is a defect of the tool, and a step only works around it. One mislabel is known: a call that only needed
`::` in front can appear as a `conflict`.

| Class | Meaning | Usual step |
|---|---|---|
| `collision/declaration` | two entities would have one name after the move | `rename`, else `stay` |
| `collision/binding` | a name in the code would find another entity after the move | `rename` or `stay` |
| `spelling` | Slip wrote a name in a way that does not parse there | report; `stay` works around it |
| `proof` | the code parses, but a result differs or could not be decided | report; `stay` or `rename` works around it |
| `unattributed` | a reader is blocked, and Slip cannot name the place or the entity | report; often there is no step |

The **kind** is one word for what was observed:

| Kind | Meaning |
|---|---|
| `sema_…` | the front end's own name for an error, such as `sema_redefinition` |
| `denotes_other` | a name denotes another entity after the move |
| `ownership_…`, `split` | two entities became one, one became two, or Slip cannot tell which entity a declaration belongs to |
| `Changed`, `Removed`, `Added`, `Derived…` | a compared result differs, disappeared or is new |
| `Indeterminate`, `unverified`, `no_answer`, `no_verdict` | there is no decision |
| `compiled`, `compiled/…` | the build compiler emits other code, rejects the result, or was not able to compare |

The fields of an item in `conflicts.json` that help most:

- `id`: the item's name. It can change when text before the place, in the same file, changes.
- `order`: 1 is a root. 2 is a later error that may only follow from the item in `after`. **Resolve roots. Leave
  order 2 alone until the next run.**
- `state`: `open`; or `looked_past`, which means that Slip pretended this one was solved to find what is hidden
  behind it. Such an item still has to be resolved.
- `readers.count`: how many readers it blocks. A reader can be blocked by several items.
- `place`, `message`, `entities`: where, what, and which entities. An entity's `side` says whether it moves, was
  in the destination already, stays or is read-only.
- `tried`: the spellings that Slip tried, and what refuted them.
- `resolutions`: the steps. `line` goes into the steps file, `command` is what you run, `effect` says what
  follows. `workaround` marks a step that hides a gap. `needs` says that this tool cannot do the step yet.

**Who decided.** Four counts add up to all readers of the first judged result:

| Count | Readers that |
|---|---|
| `decided_by_records` | the front end's records alone accepted |
| `decided_by_compiler_equal_rows` | needed the build compiler's equal code, with no differing record |
| `decided_by_compiler_differing_rows` | were accepted by equal code although a record differs |
| `not_decided` | nobody accepted. This has to reach 0 |

In this version the move is judged by the records and by comparing the code that your build's compiler emits.
That comparison covers only what the commands compile.

## Step 3: resolve

Go through **every** root item, then run once. One run per item wastes a whole pass each time.

### Choose

- **Rename** when the name collides with one in `NEW` and the owner of the code accepts a new name. The entity
  then moves with everything else.
- **Stay** when the entity must keep its name, or its users outside the component need it under `OLD`. It
  remains in `OLD`. A stay can create new items for code that used it, so prefer a rename where both are
  possible.
- **Waive** nothing in this procedure. See below.

Names are the owner's decision. Take the proposed name only if nobody has a better one.

### `stay`

One line in the steps file, copied from the item:

```text
stay old_namespace::parse(int)
stay @<key>
```

The second form is for entities that have no writable name. The key is valid for this state of the code only:
after an edit, take it from a new list.

### `rename`

A rename is done **before** the next pass, by `slip rename`. The line in the steps file does not carry it out.
It makes the next pass check that it was done:

```text
rename old_namespace::Widget Widget_old class
```

The form is `rename <qualified old name> <new identifier> [class|function|variable]`. The proposed name is the
old one with the last part of `OLD` behind it. If you choose another, change the command and the line alike.

The item's `command` renames with `--db`. Slip then does not know that the database is complete, and it refuses
to write if the name also stands in text that no build compiles, such as the argument of an `assert` under
`NDEBUG`. So make a plan that says so, and name the plan instead:

```bash
"$S" plan --closed-world --db db-b.json --store "$OUT/store" -j "$JOBS" > "$OUT/plan.txt"
PLAN=$(sed -n 's/^plan //p' "$OUT/plan.txt")
"$S" rename --plan "$PLAN" --from "$OLD::Widget" --to Widget_old --kind class --free-in "$NEW" \
  "${owned[@]}" --store "$OUT/store" -j "$JOBS" --memory 9G --write > "$OUT/rename.log" 2>&1
echo "exit $?"
```

`slip plan` prints `plan <id>` as its first line. The same form was run on a code base built with `-DNDEBUG`.
The command that the pass prints after `not applied` is the `--db` form too: use the form above, with its
`--from`, `--to`, `--kind` and `--free-in`.

Take `--from`, `--to`, `--kind` and `--free-in` from the item's `command`. Leave out `--free-in` if the command
has none. Make a new plan before each rename, because the one before it changed the files. To look before you write, replace `--write` by `--patch
"$OUT/rename.patch"`.

A rename covers all functions of one name together, classes that are no templates, functions, function
templates, variables and variable templates. It does not take enumerations, enumerators, aliases, class
templates, members or functions with C linkage: use `stay` for those.

| Exit status | Meaning |
|---|---|
| 0 | done: every reader resolves as before, with the new name |
| 1 | refused, and normally nothing is written. The log gives the cause |
| 2, 3 | the command line, or an input such as a `--free-in` namespace that does not exist |
| 4 | incomplete: some reader gave no answer |

Read the end of the log even after 0:

- `renamed <n> places; <m> written unjudged; <k> left`, with one line for each place that no build compiles.
  **Written unjudged** is typically the argument of an `assert` that the build drops. Slip changed it, and no
  compiler has seen it. Look at each one, or build once without `NDEBUG`.
- **Left** places still have the old name: text under `#if 0`, or an operand of `#` or `##`.
- Mentions in comments and strings are listed and never changed.

Then rebuild the component, run its tests, look at `git diff`, and commit. Regenerate generated files if the
rename touched what they are made from. A rename changes the text of `typeid(T).name()` for a renamed class.

If the refusal is `name_taken`, choose another name. If it is `not_owned`, a file you may not edit uses the
name: use `stay`. After any other refusal use `stay` and report the cause.

### `waive`

The steps file also has `waive <id> <evidence> "<reason>"`. It accepts readers whose compiled code was compared
and found equal. With `--closed-world` the pass accepts those by itself, so **there is nothing to waive here**.
A waiver never applies to a collision, a spelling or a differing result. The similar line `accept-change` is
reserved and is refused as `not available`. If you need to accept a change that is real, report the class of the
item: this version has no step for it.

### Write the steps file

```bash
cp "$OUT/rounds/steps.next" "$OUT/steps"
```

This takes every proposed line. Then edit `$OUT/steps`:

- Delete the line of any item you decided differently, and add yours.
- Keep a `rename` line only if you ran that rename. For a collision the rename is proposed first.
- A line proposed for a `gap` is a stay that hides a defect. Keep it if you want to go on, and report the gap
  all the same. Mark it with a comment (`# gap`): it should go when the tool is fixed.

## Step 4: run again

Run the command of Step 1 again with the same `OUT` and the edited `$OUT/steps`. The lines are checked before
anything is judged. Exit status 3 names the line and says why:

| Text | What to do |
|---|---|
| `not applied` | the rename was not run, or was refused. The message prints the command |
| `not checkable` | the name is not one that this step can take. Remove the line; use `stay` |
| `stale` | a `waive` line is about an item that is gone. Remove it |

A bad `stay` line ends otherwise: exit status 1 with `stop_reason` `fold_error`, and the `fold_error` of the
round is `policy_names_nothing` (renamed, or an old key) or `policy_ambiguous` (several entities). Copy the line
from the last list, with its parameters.

Compare the new list with the last by counts. There are three ways to end:

1. **Published.** Exit status 0. The log says `moved M/N, declared stays S, waived W`. `plan_state` in the
   summary is `complete`; `declared_partial` if your stays kept something; or `partial` if something stays for a
   rule of its own, for example because a read-only library declares it.
2. **A shorter list.** Go to Step 2. A few new roots are normal, since an error can hide another one.
3. **No fewer open roots in two runs in a row.** Stop. This is a finding, not a reason for a third turn.

After publishing, check the result with the real build, **in the working copy**:

```bash
cd "$ROOT" && patch -p0 --batch --forward --no-backup-if-mismatch < "$OUT/final.patch"
```

Build, link and run the tests. Report the three results. For a run on the moved tree, take the `rename`
lines out of the steps file first: they are done, and their names are in `NEW` now (with them the run ends
with status 3, `not applied`). With the `stay` lines alone it ends with status 0 and `nothing to publish`.

The option `--outcome-digest first` is **experimental** and not part of this procedure. It lets the front end
accept a reader without the build compiler when its own digest of the results is equal, and adds the count
`decided_by_digest`. Leave it off unless you are asked to try it.

## Known limits of this version

1. **A `checked` rename can be incomplete.** A `rename` line that has a kind reads `checked` although a
   using-declaration (or a structured binding) in `OLD` still gives the old name. The pass after it is judged
   like any other, so nothing wrong is published; the collision can come back in the list.
2. **A printed rename command can be refused.** Seen for a member of an explicit specialization, a name
   written by a macro of a read-only header, and a name declared by a block-scope `extern`. The next pass
   prints the same command again. Use `stay` for the entity, and report the form.
3. **Places that no build compiles.** With a plan made with `--closed-world`, `slip rename` leaves such a
   place as it is and lists it (changed in v0.10). `--write-unjudged` writes these places too, and lists them
   as written unjudged.
4. **Templates that nothing instantiates.** A call in a template that no command instantiates has no result to
   compare. It is not judged and not listed.
5. **An entity of the destination without its name.** The other side of a `collision/binding` can appear as a
   key with the side `unknown` in place of its qualified name. The place and the message still say which it is.
6. **Printed names.** A string that the compiler makes from a name (`__PRETTY_FUNCTION__`, the name in
   run-time type information) changes with a move. A reader that keeps such a string is refused by the compiled
   comparison, as a `proof` item. This version has no step that accepts it: report the count.
7. **Gaps that only follow a collision.** The first list can hold `gap` items that are there only because a
   collision is: they are marked `after` that item, and they go when it is resolved. Do not resolve them and do
   not report them as gaps. Read and report the root counts (`conflicts root_label`, `conflicts root_class`).
8. **A `proof` item of the kind `compiled`** counts and names the symbols that differ (`symbols_differing`,
   changed in v0.10). The message names the first three; the count is whole.
9. **Two rare shapes of the list.** A function with internal linkage that a header defines can be shown with
   the side of another entity of the same name and type. One text that is included inside two different
   namespaces gives one item for both. In both cases the verdict of the run is right; only the item is not.

10. **A symbol name written by hand.** An `asm` label on an explicit specialization or on a friend that spells
    the symbol of a renamed function is not seen: the rename is written, and the result does not link.
11. **A renamed name written qualified inside a printing macro's argument** (`CHECK(old::f(x))`) refuses the
    rename (`finding changed`). Written unqualified, the rename is accepted since v0.10.
12. **A text that the preprocessor makes from a name** (`#x` of an argument that names a moved entity, the
    message of an assertion) changes with a move. Where such a text reaches a type or a constant that the
    records compare, the reader is refused with `Changed` items of the class `proof` and no step. Report the
    count; the next version judges these readers by the front end's digest of the resolved program.
13. **An entity can stay although no `stay` line names it,** when Slip cannot write one of the namespace blocks
    that hold it (the log says `not written`, the census of rules `S6:pin`). The run can still publish. Report
    the number; the next version lists each such block as a gap and proposes the `stay` lines.

## A whole code base: measure first

A first run over every command of a large code base is a **measurement**. Do not resolve its list. One refused
reader stops the publication, so the list of a first run is long, and most of it repeats a few causes. What the
run is for:

- **Does the front end read every command** (Part A of the first look, on the whole database): the number of
  commands, how many parse, and the error classes of those that do not, as `counts.py` prints them.
- **Time and memory**: the wall time of each phase and the largest resident memory of any process. Take them
  from the summary and the log; for the top process use `/usr/bin/time -v` in front of the command of Step 1.
  Give `-j` the cores you have and `--memory` what all workers together may use.
- **The plan**: entities proposed to move, and those that stay, by rule (the census in the log).
- **The causes**: `conflicts root_label`, `conflicts root_class`, `conflicts kind`, `blocked_readers_distinct`,
  and who decided. Not the items themselves.

If it runs out of memory or of time, that is the result: stop it with SIGTERM (never SIGKILL the top `slip`
process), and report the phase it was in, the last `wall` and `peak_rss` lines and the size of the store. If a
command does not parse, the pass stops before judging: report Part A's counts, take those commands out as
"Between A and B" says, and run the pass on the rest.

The number of blocked readers of such a run is an upper bound, not the state of the tool: limits 6, 12 and 13
block readers that the next version accepts.

## A gap is a defect of the tool

Each `gap` is worth more to the tool than to your migration. For each class and kind of gap report:

- the class, the kind, the number of items and of readers they block;
- for the most frequent ones, a **minimized, standalone C++ program** that shows it: one file, a small `OLD` and
  `NEW` namespace, every identifier renamed, nothing of the code base left. Check that the build's compiler
  accepts it, and that the one pass on it alone gives the same class and kind;
- its compiler flags, without paths, and whether the `stay` worked around it.

The `report` field of an item holds paths and names. Do not send it from code that is not public.

## The report, in this order

Counts only. After each run, before the next one removes the list:

```bash
python3 "$K/counts.py" --summary "$OUT/summary.json" --conflicts "$OUT/rounds/conflicts.json"
```

Leave out `--conflicts` for a run that published. Read the output before you send it. The lines that begin with
`conflicts` are:

| Line | Is |
|---|---|
| `items`, `root`, `later_error` | items of the list, and how many are roots or later errors |
| `label`, `class`, `kind`, `state` | items by each of these. A word the script does not know is `other` |
| `readers …`, `blocked_readers_distinct` | readers of the first judged result; those that are blocked, each counted once |
| `blocked_readers_summed_over_items` | the items' reader counts added up. A reader under two items counts twice |
| `decided_by_…`, `not_decided` | who decided, as in Step 2 |
| `ready_step …`, `ready_step_workaround …` | items with a usable line, by kind of step. An item can have several |
| `without_ready_step` | items that no line resolves |

1. Machine, compiler version, Slip's `--version` line and commit.
2. Part A of the first look, if it is new: the counts.
3. For each run: exit status, wall time, and the counts.
4. For each turn: how many `rename` and `stay` steps you used, how many stays only hide a gap, how many renames
   were refused and with which of Slip's words, and how many places were written unjudged or left.
5. The end: published, or where it stopped. If published: build, link and tests of the patched copy.
6. The gaps, with their programs.
7. Every place where this procedure was wrong or unclear, with the form that worked.

## If something fails

| What you see | What to do |
|---|---|
| `stop_reason` `fold_error` | a unit does not parse (`observer_errors`), or a `stay` line is bad: see Step 4 |
| `judged_control.stop` in the summary is `budget_exhausted` | the list may be incomplete. Resolve it, or run again with `--judge-rounds 80` |
| status 1 and no `conflicts.json` | look for the three stops above; also check that `--rounds-dir` was given |
| `slip rename` refuses with `not_compiled` places | you used `--db`: use the plan made with `--closed-world`. Else see which places the log lists |
| `slip: command not found` for a copied command | write `"$S"` in place of `slip` |
| the build fails after a rename | go back to the last commit, use `stay`, and report the shape of the error |
| the build or a test fails on the published patch | **the most important finding there is.** Keep everything, and report it first |
| anything else | the table at the end of [first-look.md](first-look.md) |
