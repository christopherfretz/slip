# One pass and a list: a namespace migration resolved by steps

This procedure moves a component from `OLD` to `NEW`. Slip plans the move of everything at once and judges the
whole result. It then does one of two things. It publishes a patch in which every translation unit was accepted,
or it publishes nothing and writes a list of causes. You resolve the causes with steps that Slip carries out or
checks, and run again.

Status: v0.19, 2027-01-01. The tool is Slip's `main` branch: every unit in it was reviewed on its own. The pass
of Step 1 was run as written on an open-source component that moves into a populated namespace (GCC 13,
`-std=gnu++23`, `-DNDEBUG`). With 104 translation units it published with **no `stay` line**, after 4 renames
by `slip rename`; with 168 it published with no `stay` line after the same renames and **one edit of the
source by hand** (a namespace that Slip could not rename then). Both results build, link and pass the same tests
as before the move. Since v0.13 that hand edit is a `slip rename --kind namespace` (limit 16). If a
step is wrong for your code, report the form that worked. For a first run over a whole code base, read
["A whole code base: measure first"](#a-whole-code-base-measure-first) before Step 1.

## Rules (they outrank every step)

1. **The pass reads. A rename writes.** `migrate run` writes only below `OUT`. `slip rename … --write` **edits
   the checkout**. [First look](first-look.md) was read-only throughout, this procedure is not. Work on a
   disposable copy or on a branch of your own, start with a clean `git status --short`, and commit after each
   rename that builds.
2. **The goal is a completed migration: everything owned moves.** A `stay` is for an entity that must keep
   its old namespace for a reason of its own. It is never the way out when something else does not work. The
   order, for every root item (see "Choose" in Step 3):
   1. Slip has the step, such as `slip rename`: use it.
   2. The language is in the way and Slip has no step for the edit that resolves it: **edit the source by
      hand**, in a commit of its own, before the next pass, and log the edit. The log is the list of what Slip
      has to learn next.
   3. Slip itself is wrong (it could not write, prove or list something that is right): report it with a
      minimized program. It does not count as resolved. If you must go on, make the smallest edit that
      avoids the defect, in a commit of its own, and count it apart.
   4. `stay` only for what really has to stay.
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

You do not need the runs of Parts B and C. Since v0.11 the pass asks no compiler (see Step 1), so the wrapper
and the `compilers` array are needed only for the optional cross-check of Step 4 and for your own build of the
result. Two more settings:

```bash
owned=(--owned "$ROOT/component" --owned "$ROOT/tests")   # the --owned pairs of `ownership`, alone
touch "$OUT/steps"                                        # your steps file, empty at first
```

The database must cover every build in scope: the tool answers for the builds that it shows, and for no
other. Since v0.16 that is its only behaviour, and the option `--closed-world` that asked for it is gone:
a command that still passes it is refused as an unknown option.

### Declare what you link

The run answers only for what the database shows. A library that a program links, and whose headers no unit of
the database reads, is invisible to it. If the move gives one of your entities the qualified name of an entity
of such a library, the program has two different things with one name. **The run then publishes, and the
program is wrong without any diagnostic**: the linker can take one definition for both. This was seen in a
large program: it published, it linked, and it crashed when optimized.

The cure is to declare those headers with **added units**. An added unit is a source file that holds only
`#include` lines, one for each header of one directory. It is in the database, it is not owned, nothing in it
moves, and no build compiles it. With it the run sees both names and lists a `collision/declaration` with a
`rename` step.

**Which libraries.** Every static library or object that is linked into a program of the database, and whose
headers no unit reads already. Begin with the libraries that have names under `NEW`. Include a library's
private headers if you have them: their names clash in the same way. If you are not sure that a header is
read, add it: a header that two units read does no harm.

1. Write one unit for each header, alone, and parse them. `--like` names a source file of the database whose
   command can parse these headers (a unit of the library itself, or one that includes the library). For
   another library give `--like <header directory>=<source file>` as well. `--out` must be outside every owned
   directory.

   ```bash
   LIB=(--headers /path/to/library/include --db db-b.json --like /path/to/source.cpp)   # --headers can be repeated
   about() {   # the headers that the refused units of an error file are about
     grep -E '^slip: (diagnosed|rejected|failed|crashed|timed out|lost|killed)' "$1" |
       grep -oE '/[^ :]*/see-[^ :]*\.cpp' | sort -u |
       while IFS= read -r f; do tail -n 1 "$f"; done | sed -n 's/^#include "\(.*\)"$/\1/p'
   }
   python3 "$K/added-units.py" "${LIB[@]}" --each --out "$OUT/see1" --add-db "$OUT/see1.json"
   "$S" parse --db "$OUT/see1.json" --store "$OUT/store-see" -j "$JOBS" > "$OUT/see1.out" 2> "$OUT/see1.err"
   about "$OUT/see1.err" > "$OUT/alone"
   ```

2. Some headers parse only after the others of their directory. Try each header that failed in that place.
   What fails again is dropped. If `$OUT/alone` is empty, make an empty `$OUT/drop` and go on with 3.

   ```bash
   python3 "$K/added-units.py" "${LIB[@]}" --each --last "$OUT/alone" --out "$OUT/see2" --add-db "$OUT/see2.json"
   "$S" parse --db "$OUT/see2.json" --store "$OUT/store-see" -j "$JOBS" > "$OUT/see2.out" 2> "$OUT/see2.err"
   about "$OUT/see2.err" > "$OUT/drop"
   ```

3. Write the units of the run, one for each directory, and parse them. **Every one must be `ok`**: a unit that
   does not parse stops the pass. If one is not, add the header that its message is about to `$OUT/drop`, and
   do this step again.

   ```bash
   python3 "$K/added-units.py" "${LIB[@]}" --last "$OUT/alone" --drop "$OUT/drop" --out "$OUT/see" --add-db "$OUT/see.json"
   "$S" parse --db "$OUT/see.json" --store "$OUT/store-see" -j "$JOBS" > "$OUT/see.out" 2> "$OUT/see.err"
   ```

4. Append them to the run's database. Every later command then uses `db-b.json` as it is written here.

   ```bash
   cp db-b.json db-own.json
   python3 -c 'import json; print(json.dumps(sum((json.load(open(f)) for f in __import__("sys").argv[1:]), []), indent=1))' \
     db-own.json "$OUT/see.json" > db-b.json
   ```

Keep `$OUT/see` where it is for as long as you use the database. Do not add it to `owned` or `ownership`. The
added units count as translation units and as readers in every figure: report their number apart.

**The cost is small.** One measurement: 100 added units with 1,792 headers, beside 1,242 units of the code that
moved, took about 2 % of the run's CPU time. There 46 headers did not parse alone, 13 of them parsed after the
others of their directory, and 33 were dropped.

**What this cannot cover**: a library whose headers you do not have, and a header that does not parse. Keep
`$OUT/drop`, and report the number of its lines. For these, "The symbol after-check" in Step 4 is the only
net.

## Step 1: the one pass

```bash
export SLIP_HARNESS=1
unset SLIP_REQUAL_CENSUS SLIP_MUT_ADL SLIP_TRIAL_REACH_HOLDS
"$S" migrate run --db db-b.json --from "$OLD" --to "$NEW" \
  --placement-assumptions --judged-control \
  --outcome-digest only \
  "${compilers[@]}" --relative-to "$ROOT" "${ownership[@]}" --unlisted-readonly \
  --steps "$OUT/steps" \
  --store "$OUT/store" --patch "$OUT/final.patch" --vfs "$OUT/vfs.json" --declared "$OUT/declared" \
  --rounds-dir "$OUT/rounds" --summary "$OUT/summary.json" -j "$JOBS" --memory 9G > "$OUT/migrate.log" 2>&1
echo "exit $?"
```

The differences from Part B of the first look:

- `--judge-rounds 2` is gone. The option still exists, with a default of 40. It limits how many alternative
  spellings and further plans the pass may judge. A small number gives a list that is less complete. Every
  judgment is a whole verify step: for a run over a whole code base give `--judge-rounds 3` (see "A whole
  code base: measure first").
- `--steps` is new. It names the file with your decisions. `--policy` is the same option, so give one of them.
  An empty file decides nothing.
- `SLIP_TRIAL_REACH_HOLDS` is unset. It made Slip look for stays by itself. Since v0.15 the tool no longer
  reads it: what stays is what you declare.
- `--outcome-digest only` is new in v0.11. **The front end's digest of the resolved program is the judge.** For
  each translation unit the front end parses the source and the result, and compares what every function that
  is defined or instantiated, every initializer and every class resolved to. An equal digest accepts the unit,
  also where the records could not decide. A digest that differs or is unknown refuses it, also where the
  records accept. The records explain a refusal and name its place. No compiler is asked: the one in your
  commands need not be on the machine, and the `compilers` array can be left out or stay as it is.

Do not add `--publish-unconfirmed` or `--allow-not-compiled` to get past the list. They publish what was not
confirmed, and only the owner of the code can decide that.

| Exit status | Meaning |
|---|---|
| 0 | every translation unit was accepted. `final.patch` is written, or there was nothing to change |
| 1 | nothing is published. With `stop_reason` `conflicts` there is a list. With `pass_abandoned`, `incomplete_verification` or `fold_error` nothing was judged, and there is no list. A unit that parses and that Slip cannot plan is no `fold_error` (changed in v0.13): it is an item of the class `plan` |
| 2 | the command line is wrong |
| 3 | an input cannot be used. A line of the steps file that is malformed, not applied or stale ends here too, with its line number (but see Step 4 for a run with an item of the class `plan`) |
| 4, 5 | published with units not compiled, or not confirmed. This needs one of the two options above |
| 70 | an internal error: report it |

After `conflicts`, `$OUT/rounds` holds four files:

| File | Is |
|---|---|
| `conflicts.txt` | the list to read |
| `conflicts.json` | the same with every field, for scripts |
| `steps.proposed` | one proposed line for each root cause that has one |
| `steps.next` | your steps file with the proposed lines added |

Since v0.18 the folder also holds the list of each judgment, `conflicts.judgment-<k>.json` and `.txt`, written
when that judgment ended. They are what a stopped run leaves; after a run that ended by itself, `conflicts.txt`
is the list to read.

The next run removes these files first, so keep a copy of each round. A run that publishes leaves none of them.

```bash
N=1    # the number of this run
mkdir "$OUT/run$N"
cp "$OUT/rounds/conflicts.json" "$OUT/rounds/conflicts.txt" "$OUT/rounds/steps.proposed" \
   "$OUT/steps" "$OUT/summary.json" "$OUT/migrate.log" "$OUT/run$N/"
cp "$OUT/rounds/run.log" "$OUT/rounds/run-times.json" "$OUT/run$N/"    # of every run, since v0.14
```

### While it runs

Since v0.14 the run says where it is, on standard error, so with the command above in `migrate.log`. Each
step says its start and its end, and every 30 seconds how far it is:

```text
slip: [survey] start: 3090 units
slip: [survey] 1204 of 3090, 8 running, 90 s, top process 640 MiB
slip: [survey] still running after 60 s: <file>
slip: [survey] done: 3090 units, 412.3 s, top process 812 MiB
```

**Normal is** the name of a step, a count that grows from one line to the next, and then the next step. A step
that a run can take more than once has a number (`fold 2`, `judgment 2`). The steps `database`, `compilers`,
`fold <n>`, `reduce <n>`, `image <n>`, `list <n>` and `publication` do not count what is done: their line has
the seconds and the memory alone. A job that has run for 60 s is named, and again every 5 minutes; a file
that is named again and again is the unit that costs. `failed:` in place of `done:` says that the run failed
in that step.

- `$OUT/rounds/run.log` has the same lines with the time of day (UTC) in front, and what explains a step:
  each job at its end with its seconds and its peak memory, each fold with its movers and stayers, each plan
  gap, and why a run failed. Each line is written when it is made, so the log of a run that was stopped or
  killed ends in the step it was in. Look at it from a second shell: `tail -f "$OUT/rounds/run.log"`. **It
  holds paths and names, and does not leave the machine** (Rule 3).
- `$OUT/rounds/run-times.json` is written at the end of the run, also of one that ends with a list, with a
  failure or by SIGTERM. It has the seconds of each step and the size of the top process, and neither a path
  nor a name. Send it back as numbers, see "The report".
- `--quiet` switches the lines on standard error off. The two files are the same with it.

A new run with the same `OUT` begins both files anew: copy them as above. A run that ends before it opens its
store (a bad line of the steps file, for example, or a store that another run holds) writes neither, and the
files that are there are then of an earlier run. Only `migrate run` writes them. `slip rename` says the same
lines for its own steps and writes no file.

### What each step is

A run is a row of steps, and every second of it is in one of them. In the order of a run:

| Step | What it does | Where the work is |
|---|---|---|
| `steps file` | reads your decisions and checks each line | top process |
| `store` | opens the store for this run alone | top process |
| `database` | reads the compilation database | top process |
| `compilers` | finds out which compiler each command of the database runs, and asks each one about itself | the compilers |
| `survey` | parses every unit once and records what it declares and what it names | workers |
| `survey, placements: …`, `survey, with placements` | with `--placement-assumptions`, as in the command above: works out where moved declarations are placed, and parses again with that known | workers |
| `fold <n>` | **one decision, made from all the facts at once:** what moves, what stays by a rule or by your `stay` lines, and what is tied to what | top process |
| `plan <n>` | writes, for each unit, the edits that the decision needs | workers |
| `reduce <n>` | brings the units' edits of one file together into one set | top process |
| `plain map` | **the "before" picture:** the resolved program of the unchanged source, once in a run | workers |
| `image <n>` | writes the edited files into the image | top process |
| `judgment <n>` | parses every reader in the image and compares its resolved program with the "before" picture | workers |
| `list <n>` | makes the items from what the judgment refused | top process |
| `publication` | writes the patch, if every reader is accepted | top process |

A step with `, read` behind its name is the top process taking in what the workers of the step returned.

**What the numbers tell.** `judgment 2` after `judgment 1` is the search: other spellings for the places
that were refused, judged again. **A new `fold` is more than that: the decision itself had to change**,
because a judgment or a plan showed that something cannot move, or cannot stay, as decided; `plan`,
`reduce` and `image` with the same number follow it. The `plain map` is not made again. A run that ends
with `list <n>` and no `publication` ended with its list; one that ends with `publication` published.
On a large run `survey`, `plan 1`, `plain map` and each `judgment` are the long steps, and the first
`judgment` is the one that needs the most memory.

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
| `collision/declaration` | two entities would have one name after the move | `rename`; a hand edit where `slip rename` cannot take the entity |
| `collision/binding` | a name in the code would find another entity after the move | `rename`; a hand edit where Slip has no step |
| `spelling` | Slip wrote a name in a way that does not parse there, or cannot write a namespace block | report (a defect); see limit 16 for a few forms that are a collision |
| `proof` | the code parses, but a result differs or could not be decided | report (a defect, or a real change that the owner must see) |
| `plan` | Slip could not plan one unit, for whatever reason (since v0.13; in v0.12 only `unit_unknown`). The rest was planned and judged, and nothing is published | no step lifts it: report (a defect), with the message. For `lookup_unknown` a hand edit of the named call does, see below |
| `change/name_text` | nothing changes but strings that the compiler makes from a name | `waive-class name-text` |
| `unattributed` | a reader is blocked, and Slip cannot name the place or the entity | report; often there is no step |
| `stay` | (since v0.18) no reader is refused for it: one entity stays by a rule of the tool, and others that are tied to it stay with it (`stay_spreads`). These items come first, the one with most followers at the top | report the rule and the ties by count; a hand edit that lets the root move (define the member that is only declared, for example) frees its followers |

The **kind** is one word for what was observed:

| Kind | Meaning |
|---|---|
| `sema_…` | the front end's own name for an error, such as `sema_redefinition` |
| `denotes_other` | a name denotes another entity after the move |
| `ownership_…`, `split` | two entities became one, one became two, or Slip cannot tell which entity a declaration belongs to |
| `Changed`, `Removed`, `Added`, `Derived…` | a compared result differs, disappeared or is new |
| `Indeterminate`, `unverified`, `no_answer`, `no_verdict` | there is no decision. Since v0.18 a reader without a verdict (`gap unattributed (no_verdict)`) no longer ends the search: the other readers are judged on, and nothing is published while one such reader is left. Run again, and report the item's words if it stays |
| `digest_different` | the front end's digest of the result differs from that of the source |
| `digest_unknown` | the front end could not digest the unit. **Report it first**, see "A gap is a defect of the tool" |
| `opening_not_written` | Slip cannot write one of the namespace blocks of an entity (limit 13) |
| `unit_unknown` | class `plan`: Slip cannot say where the text of an entity is, or what holds a use of it. The `state` of every item of this class is `refused` |
| `lookup_unknown`, `ordinary_lookup_unknown` | class `plan` (new in v0.13): Slip cannot say what a lookup finds, or what its result depends on. The place is the call or the name, if the refusal has one |
| `extract_refused` | class `plan` (new in v0.13): a refusal without a word of its own |
| `name_text` | a string that the compiler makes from a name changes (limit 6) |
| `stay_spreads` | class `stay` (since v0.18): see the class |
| `place_read_two_ways` | (since v0.18) one place in a shared file, such as an entry of a list file, is read by two sources that need two texts there: one needs the new qualified name, another declares, pastes or finds a local name. The item names both readers' texts. A hand edit of the macro or of the entry is the way |
| `digest_disagrees`, `cross_check_…` | only with the cross-check of Step 4: the build compiler's code differs, it failed, or it gave no usable answer |
| `compiled`, `compiled/…` | only without `--outcome-digest only`: the build compiler emits other code, rejects the result, or was not able to compare |

**One cause, one item (since v0.18).** Under the digest each cause is one item that holds every reader of
that cause: `gap proof (digest_unknown)` for each reason, `gap proof (digest_different)` for each first
differing row, with `readers: <n>` and the records' findings as `records:` lines. An item that no step
helps says so: `step: none, a gap of the tool (<no verdict|front end|digest|spelling|proof>)`, and the head
of the list counts them (`items without a step: <n> of <all>`). **Propose no `stay` for such an item**: it is
a defect to report, with its count. The head also says why the search stopped (`why the search stopped: …`).
The ids of items are new in v0.18: an id of an older list does not match.

**An item of the class `plan`** has no step, and nothing is published while one is there. For `lookup_unknown`
and `ordinary_lookup_unknown` the list says what lifts it: qualify the name at the item's place by hand, as in
`::f(x)`, and run again. Report it as well, with the item's words, and count the edit with the defects that
you edited around (Rule 2). The plan was made without that unit, so another item can be a consequence of it.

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
  follows, and `when` says when to take a step that is not simply one of several. `workaround` marks a step that
  hides a gap. `needs` says that this tool cannot do the step yet.

**Who decided.** These counts add up to all readers of the first judged result:

| Count | Readers that |
|---|---|
| `decided_by_records` | were accepted with no row of the records against them. `decided_by_digest` says how many of these the digest accepted; it is not added |
| `decided_by_digest_over_records` | the digest accepted although a row of the records refuses them or differs. The summary names the rows (`overruled_records`) |
| `decided_by_compiler_equal_rows`, `decided_by_compiler_differing_rows` | 0 with `--outcome-digest only` |
| `not_decided` | nobody accepted. This has to reach 0 |

In this version the move is judged by the front end's digest alone. It is the front end's own reading of the
program, and it covers what the commands compile: code that no command instantiates or emits is not judged.
The summary has more: `digest_table` (the records' verdict against the digest's, for every reader),
`decided_by_digest_as` (equal, or equal but for accepted texts), `refused_over_records` (the records accept,
the digest refuses) and `records_accept_digest_unknown`. `counts.py` prints all of them as numbers.

## Step 3: resolve

Go through **every** root item, then run once. One run per item wastes a whole pass each time.

### Choose

For each root item, in this order (Rule 2):

1. **Rename with `slip rename`** when the name collides with one in `NEW`. The entity then moves with
   everything else. Names are the owner's decision: take the proposed name only if nobody has a better one.
   Several renames of one list go into one run (`--renames`, below).
2. **Edit the source by hand** when the language is in the way and Slip has no step for the edit: the entity
   is of a kind that `slip rename` does not take (see below), or the cure is another edit altogether, such as
   a qualifier or a using-declaration. One commit for each such edit, before the next pass, and one line in
   your log: what the shape was, why no step of Slip's did it, how many places in how many files. Build and
   run the tests after it, as after a rename.
3. **Report a defect of the tool** when the item is a `gap` and nothing in the code is in the way: Slip could
   not write a name, could not prove an equal result, could not plan a unit (class `plan`). Send the minimized
   program ("A gap is a defect of the tool"). Such an item is **not resolved** by any step. If the run has to go on,
   make the smallest edit of the source that avoids the defect, in a commit of its own, and count it apart
   from the edits of 2.
4. **Stay** only when the entity must keep its old namespace: users outside the component that cannot be
   edited need it under `OLD`, or the owner says so. A stay can create new items for code that used it.
5. **`waive-class name-text`** when the list has items of the class `change/name_text` and the owner accepts
   that these strings change. See below.

Do not use `stay` because a rename was refused or because an item has no step. That only keeps a part of the
code out of the migration, and it hides what the tool has to learn.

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

The form is `rename <qualified old name> <new identifier> [class|function|variable|namespace]`. The
proposed name is the old one with the last part of `OLD` behind it. If you choose another, change the
command and the line alike.

The item's `command` renames with `--db`. Slip then does not know that the database is complete, and it refuses
to write if the name also stands in text that no build compiles, such as the argument of an `assert` under
`NDEBUG`. So make a plan that says so, and name the plan instead:

```bash
"$S" plan --db db-b.json --store "$OUT/store" -j "$JOBS" > "$OUT/plan.txt"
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
templates, variables and variable templates, and since v0.13 a named namespace below the global scope, only
with `--kind namespace` (limit 16). It does not take enumerations, enumerators, aliases, class templates,
members or functions with C linkage: for those, rename by hand as "Choose" says, and log it.
A rename by hand has no judge: build, run the tests, and let the next pass judge the move.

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

The log also has the lines of "While it runs", for the steps `database`, `map`, `reduce`, `judgment`,
`judgment, read` and `write`. `--quiet` leaves them out.

**Several renames in one run** (new in v0.14). Use it when one list gives you more than one rename. Write
the `rename` lines into a file and give it with `--renames`, in place of `--from`, `--to` and `--kind`:

```bash
grep '^rename ' "$OUT/rounds/steps.proposed" > "$OUT/renames"    # then delete and edit lines as you decided
"$S" plan --db db-b.json --store "$OUT/store" -j "$JOBS" > "$OUT/plan.txt"
PLAN=$(sed -n 's/^plan //p' "$OUT/plan.txt")
"$S" rename --plan "$PLAN" --renames "$OUT/renames" --free-in "$NEW" \
  "${owned[@]}" --store "$OUT/store" -j "$JOBS" --memory 9G --write > "$OUT/rename.log" 2>&1
echo "exit $?"
```

- **The file.** A line is `rename <qualified old name> <new identifier> [class|function|variable]`, as in
  the steps file; or a comment that begins with `#`; or empty. Any other line, such as a `stay`, is refused
  with its number (status 2), so the steps file itself can be given only if it has nothing else. The kind
  is given on each line; a line without one means what the command without `--kind` means. `--free-in` is
  given on the command line and holds for **every** line, as does every other option: put a rename whose
  command has another `--free-in`, or none, into a run of its own. A line of the kind `namespace` is refused:
  rename a namespace alone, with `--kind namespace`.
- **Every old name is a name of the source before the run.** After `rename n::Alpha Omega class`, a member
  is still written `n::Alpha::f` in the file. The order of the lines has no meaning.
- **Refused before any work** (status 2, with the numbers of both lines): two lines with one old name; two
  lines with one new identifier, in whatever namespaces; and a new identifier that is the last part of
  another line's old name (a chain or a swap). Do such renames in two runs.
- **One run does all of them**: one plan, one map of every reader, one image with all edits, one judgment.
  Measured on an open-source library of 157 translation units with 8 workers: four renames took 498 s one
  after the other and 132 s in one run, and wrote the same bytes.
- **All are written or none.** If the edits of one line are refused (`name_taken`, for example), or one
  reader is not accepted, the status is 1 and nothing is written. After the lines of a single rename (there
  `renamed <n> places; …` is the total), the log has the places of each line of the file, a line for each
  refused reader, and a line for each rename:

  ```text
  line 2: renamed 5 places; 0 written unjudged; 0 left
  refused reader <file>: mismatch; lines 2, 3
  rename 2 n::Alpha -> First: accepted in 3 readers, refused in 0
  rename 3 n::Beta -> late: accepted in 2 readers, refused in 1: mismatch
  ```

  `refused reader` names the lines whose edits or names that reader holds, not the line that is the cause.
  A refused run does not say which lines would be accepted without the others: take the lines that the
  refused readers name out of the file, run the rest, and run those lines one at a time. The exit statuses
  are those of the table above.
- **Two old names with one last part** (`a::size` and `b::size`) are allowed in one file. Such a run can be
  refused where the two renames one after the other are accepted, and with `--write-unjudged` it writes no
  unjudged place of that name and lists them as left. If that happens, run these two one after the other.

The form with `--from` and `--to` works as before, and a file of one line is the same run. After the run, add
the `rename` lines to the steps file as for single renames: the next pass checks each of them.

Then rebuild the component, run its tests, look at `git diff`, and commit. Regenerate generated files if the
rename touched what they are made from. A rename changes the text of `typeid(T).name()` for a renamed class,
and for a class in a renamed namespace.

**A generator's input is not read.** A rename edits the files that units read. If the renamed name also stands in
what a build step turns into a header (a table, a template, an interface description), rename it there by hand
in the same commit. Otherwise the next rebuild writes the old name back, and the build fails. Search the
inputs of your generators for the old name after each rename, and log the edit as a hand edit.

If the refusal is `name_taken`, choose another name. If it is `not_owned`, a file you may not edit uses the
name: that entity has a reason to stay, so use `stay`. `subject_read_only` says the same of a declaration: a
file you may not edit declares the entity, or opens the namespace, that you want to rename. Any other
refusal is a finding: report the cause with
Slip's word for it, and go on by "Choose", 2 or 3. Not by a `stay`.

### `waive-class name-text`

A move changes the names of what moves, and so each string that the compiler makes from such a name:
`__PRETTY_FUNCTION__`, `__func__` of some entities, the name of a type at run time. No edit and no `stay` of a
caller keeps such a string. A reader in which nothing else changes is in an item of the class
`change/name_text`, with the label `conflict`: the program does change, and someone has to say that this is
meant. One line of the steps file says it for all such items:

```text
waive-class name-text "the logs may show the new names"
```

The reason must not be empty. The line is never proposed, and it can stay in the file. A run that publishes
with it lists every such place (`waived_name_text` in the summary, and lines in the log). A changed line or
column number (`position`) is never accepted by it. See limit 6 for what the line cannot see.

### `waive`

The steps file also has `waive <id> <evidence> "<reason>"`, for rows that the records could not decide. The
pass settles those by itself, so **there is nothing to waive here**. It never
applies to a collision, a spelling or a differing result. The similar line `accept-change` is reserved and is
refused as `not available`. If you need to accept a change that is real and is no string made from a name,
report the class and the kind of the item: this version has no step for it.

### Write the steps file

```bash
cp "$OUT/rounds/steps.next" "$OUT/steps"
```

This takes every proposed line. Then edit `$OUT/steps`:

- Delete the line of any item you decided differently, and add yours.
- Keep a `rename` line only if you ran that rename. For a collision the rename is proposed first.
- **Delete every proposed `stay` line that you did not decide yourself.** A line proposed for a `gap` is a
  stay that hides a defect, and a line proposed for a collision is the second choice after the rename. Keep a
  `stay` only for an entity that has to stay (Rule 2). For a rename that you made by hand there is no line.
- For a namespace that collides no line is proposed (limit 16). After its rename you can add
  `rename old_namespace::format format_old namespace`, and the next pass checks it.

## Step 4: run again

Run the command of Step 1 again with the same `OUT` and the edited `$OUT/steps`. The lines are checked before
anything is judged. Exit status 3 names the line and says why:

| Text | What to do |
|---|---|
| `not applied` | the rename was not run, or was refused. The message prints the command |
| `not checkable` | the name is not one that this step can take. Remove the line; rename by hand ("Choose", 2) |
| `stale` | a `waive` line is about an item that is gone. Remove it |

A bad `stay` line ends otherwise: exit status 1 with `stop_reason` `fold_error`, and the `fold_error` of the
round is `policy_names_nothing` (renamed, or an old key) or `policy_ambiguous` (several entities). Copy the line
from the last list, with its parameters.

**With an item of the class `plan` the lines are checked less** (new in v0.13). A line can be about what only
the refused unit declares. So a `rename` whose new name is not found, a `stay` that names nothing and a stale
`waive` do not end such a run; a `rename` whose old name is still there does. Each item of a refused unit then
says that the lines of the steps file could not be checked for that reader. A mistyped line can show only
when the item is gone.

Compare the new list with the last by counts. There are three ways to end:

1. **Published.** Exit status 0. The log says `moved M/N, declared stays S, waived W`, then what was accepted
   over the records or for its texts (`records_overruled`, `waived_name_text`, `spelled_text`), then `decided by
   the outcome digest: …` and the number of readers that were accepted on the front end's reading alone.
   `plan_state` in the summary is `complete`; `declared_partial` if your stays kept something; or `partial` if
   something stays for a rule of its own, for example because a read-only library declares it.
2. **A shorter list.** Go to Step 2. A few new roots are normal, since an error can hide another one.
3. **No fewer open roots in two runs in a row.** Stop. This is a finding, not a reason for a third turn.

After publishing, check the result with the real build, **in the working copy**:

```bash
cd "$ROOT" && patch -p0 --batch --forward --no-backup-if-mismatch < "$OUT/final.patch"
```

Build, link and run the tests. Report the three results. For a run on the moved tree, take the `rename`
lines out of the steps file first: they are done, and their names are in `NEW` now (with them the run ends
with status 3, `not applied`). With the `stay` lines alone it ends with status 0 and `nothing to publish`.

**An optional cross-check.** `--cross-check-compiled`, added to the command of Step 1, also asks the build's
compiler about every reader that the digest accepts: it compiles both sides and refuses the reader if the code
differs. It needs the wrapper and the `compilers` array, and it costs two compilations for each reader. What
the digest refuses stays refused whatever the compiler says. The procedure does not need it: your build of the
patched copy, with its link and its tests, is the check. If you run it and it refuses a reader, report that
first, with the kind of the item.

### The symbol after-check

Do this for every published result, also when the build and the tests are good. It looks for what the run was not
able to see ("Declare what you link"): a symbol that your objects and a library that you link both define.

Save the state of the **unmoved** build once, before the patch is applied and after the last rename. Then
compare the moved build with it. Use the same compiler and options for both builds.

```bash
OURS=(--ours /path/to/build/component)                       # what the build makes from the owned code
THEIRS=(--theirs /path/to/libone.a --theirs /path/to/lib)    # what the programs link and the run did not own
python3 "$K/same-names.py" "${OURS[@]}" "${THEIRS[@]}" --save "$OUT/names.json" > "$OUT/names.before"     # unmoved
python3 "$K/same-names.py" "${OURS[@]}" "${THEIRS[@]}" --before "$OUT/names.json" > "$OUT/names.added"    # moved
echo "exit $?"
```

Exit status 0: the move added no such symbol. 1: it did, and the output lists them by entity. 2: an error, and
nothing was checked. A file must not be on both sides.

| Class | Meaning |
|---|---|
| `weak` | both definitions are weak. The linker takes one of them for both and says nothing |
| `mixed` | one is strong and one is weak. The linker takes the strong one for both and says nothing |
| `strong` | both are strong. The link fails; or it takes the one that it finds first, or only one is linked into each program |

Before the move many symbols are `weak` on both sides, and that is right: they are inline functions and
templates of a header that both sides read. So only what the move **added** counts. For each entity of that
list, find its two declarations:

- **Two entities with one name: rename yours.** Go back to the commit before the patch, run `slip rename` (Step
  3), add the library's header to the added units, and run the pass again. This holds for all three classes, and
  also when every test passes. **It is never waived**, and a `stay` is not the way out. If the entity is a
  template of another library, look at the types in its arguments: the clash can be the name of one of them.
- **One entity, from one header that both sides read**: nothing is wrong. Of what the move added, this is
  possible only when the other side was built from your moved headers. Write down why for each, and count them.

**This is a net below the added units, and it does not replace them.** It sees only symbols that the compiler
emitted. Two classes of one name whose members were all inlined leave no symbol and are not found, and another
compiler or another optimization level can emit them. The script reads static libraries and objects, and no
shared libraries.

## Known limits of this version

1. **A `checked` rename can be incomplete.** A `rename` line that has a kind reads `checked` although a
   using-declaration (or a structured binding) in `OLD` still gives the old name. The pass after it is judged
   like any other, so nothing wrong is published; the collision can come back in the list.
2. **A printed rename command can be refused.** Seen for a member of an explicit specialization, a name
   written by a macro of a read-only header, and a name declared by a block-scope `extern`. The next pass
   prints the same command again. Report the form, and rename by hand ("Choose", 2).
3. **Places that no build compiles.** `slip rename` leaves such a
   place as it is and lists it (changed in v0.10; since v0.16 with every plan). `--write-unjudged` writes these places too, and lists them
   as written unjudged.
4. **Templates that nothing instantiates.** A call in a template that no command instantiates has no result to
   compare. It is not judged and not listed.
5. **An entity of the destination without its name.** The other side of a `collision/binding` can appear as a
   key with the side `unknown` in place of its qualified name. The place and the message still say which it is.
6. **Printed names.** A string that the compiler makes from a name (`__PRETTY_FUNCTION__`, the name in
   run-time type information) changes with a move. Such a reader is an item of the class `change/name_text`,
   and the line `waive-class name-text` accepts all of them (changed in v0.11, Step 3). The line accepts more
   than the text: a program that computes with such a string, for instance with its length, or that compares
   it, behaves otherwise after the move and is published all the same. Report the counts
   (`waived_name_text readers` and `rows`).
7. **Gaps that only follow a collision.** The first list can hold `gap` items that are there only because a
   collision is: they are marked `after` that item, and they go when it is resolved. Do not resolve them and do
   not report them as gaps. Read and report the root counts (`conflicts root_label`, `conflicts root_class`).
8. **A `proof` item of the kind `digest_different` or `digest_unknown`** (changed in v0.11; the kind `compiled`
   is of runs without `--outcome-digest only`). `digest_different`: the front end resolved something in the
   result to something else, and the item names the first rows and the entities around them. `digest_unknown`:
   the front end could not digest the unit, and the message has its reason. Neither has a step that accepts
   it. Report both ("Choose", 3).
9. **Two rare shapes of the list.** A function with internal linkage that a header defines can be shown with
   the side of another entity of the same name and type. One text that is included inside two different
   namespaces gives one item for both. In both cases the verdict of the run is right; only the item is not.

10. **A symbol name written by hand.** An `asm` label on an explicit specialization or on a friend that spells
    the symbol of a renamed function is not seen: the rename is written, and the result does not link.
11. **A renamed name written qualified inside a printing macro's argument** (`CHECK(old::f(x))`) refuses the
    rename (`finding changed`). Written unqualified, the rename is accepted since v0.10.
12. **A text that the preprocessor makes from a name** (`#x` of an argument that names a moved entity, the
    message of an assertion) changes with a move. Since v0.11 such a reader is accepted by rule, without a
    line, and every text is listed (`accepted_spelled_text` in the summary; the log says `spelled_text R
    readers / N rows`). A value that the compiler computes from such a text is no text: a `sizeof`, the bound
    of an array, a template argument. That reader is refused as `digest_different`. A program that reads its
    own stringized text at run time behaves otherwise after the move.
    Listed are the texts that a compiled program holds. One that it does not hold (the message of a passing
    `static_assert`, a text in a function that no unit emits) can change without a row.
13. **A namespace block that Slip cannot write** (changed in v0.11). The entities that would have to stay for
    it no longer stay silently. Each such block is an item of the class `spelling` with the kind
    `opening_not_written` and the label `gap`, with a `stay` line for each of these entities, and **nothing is
    published until the lines are declared**. Declaring them can uncover another such block; the next run
    lists it. By Rule 2 this is a defect of the tool, not a reason to stay: report it, and count these lines with
    the defects that you edited around. A header with a list of macro calls that each write a namespace with a `static_assert` in it
    ends this way, or with its entities under `-:stay_not_honoured` in the census: report both counts. Still
    without a line: a name that Slip cannot write at one place can keep an entity back (`unwritten_names` in
    the summary, `S6:pin` in the census).
14. **A string literal directly followed by a name** (`"text"NAME`, with no space). Since v0.11 the front end
    reads it as the build compiler does when `NAME` is a macro. Not yet when the name is `__FILE__`, another
    macro whose name begins with two underscores, or a macro named like a literal suffix of the standard
    library: such a unit does not parse. Report how many units of Part A stop at such a place.
15. **A function with C linkage that is declared in an unnamed namespace** of `OLD` and defined elsewhere
    stays, and its callers move (changed in v0.11: it stopped the pass with `fold_error`). Where Slip can
    write the call, it is written with the path `OLD::…::name`. Where it cannot (the name is in a macro, the
    call depends on a template parameter, a using-declaration names the function, an overload of the same name
    stays beside the block), the run ends with `conflicts` and a `stay` line for the caller that works; count
    it with the defects that you edited around.
16. **A namespace of `OLD` named like something in `NEW` that is no namespace** (a function `NEW::format`
    and a namespace `OLD::format`; changed in v0.13). The language forbids the result. The list now has **one
    item** for it, of the class `collision/declaration` with the label `conflict`, for all openings of the
    namespace and all readers. It names both entities; its kind is the front end's name of the error, such as
    `sema_redefinition_different_kind`. What follows from it is marked `after`. (Before, it was dozens of
    `spelling` items without a step.) The first step of the item says to rename the namespace by hand, and
    has no line and no command. **Use `slip rename` instead**, in the form of Step 3:
    `--from "$OLD::format" --to format_old --kind namespace --free-in "$NEW"` (alone: a `--renames` file
    takes no namespace). It edits every opening and
    every place that names the namespace. It is refused, and nothing is written, if a macro's body writes one
    of these places (then edit by hand and log it), or if a file you may not edit opens or names the
    namespace (then it has a reason to stay). The last step, `stay OLD::format::*`, is only for a namespace
    that has to keep its old root. If the other entity is owned, the item can offer its rename
    too: run its `command`, but leave its line out of the steps file, which refuses it as `not checkable`. Two namespaces of one name merge and are no
    collision. Still `spelling` items with the label `gap`: an owned alias template beside a namespace; a
    namespace that one macro writes whole; and an alias of a namespace, or a using-declaration, that a
    reader has after the namespace.
17. **A template that a macro of a read-only header writes inside an unnamed namespace of `OLD`** (a test
    library's macro that defines a matcher, for example; changed in v0.13). Such a template now moves with
    its namespace and is judged like any other, if its name is an argument of the macro or is made with
    `##`. In v0.12 its reader was refused as `digest_unknown`, with a reason that ends in
    `StayInUnnamedNamespace`. That reason is left for what really stays in an unnamed namespace, as by
    a `stay` line. A macro of a read-only header whose own text names `OLD` cannot be edited: that is a
    `spelling` item of the kind `sema_undeclared_var_use`.
18. **A class template constrained by a concept and used with deduced arguments** (`Writer w(c);`) stopped the
    pass in v0.11 with `fold_error` and `unit_unknown` for a deduction guide. It is planned and judged in
    v0.12. Still open: the same for a member class template of a class template, where the front end stops
    with an internal error; and such a template that is declared to stay while its concept moves, or whose
    alias template is declared to stay, which ends with a `proof` item.
19. **A member such as `std::unique_ptr<X>` where `X` is completed later in the unit** (new in this list; the same for
    another template whose `constexpr` members need `X` complete). At `-std=gnu++23` the front end refuses
    such a unit, although GCC accepts it: the unit does not parse. **Count these units in Part A** of the first
    look: they are among the units that do not parse, with an error about an incomplete type. Report the
    count. For a handful, a patch of the source is the way: declare the destructor, or the member function that
    needs `X`, in the class and define it out of line after `X` is complete. Log it as a hand edit.
20. **What you link is part of the closed world.** The names of a library whose headers no unit of the database
    reads are not seen. A move onto such a name is published, and the program then has two entities with one
    name, without a diagnostic. Cover it on both sides of the pass: "Declare what you link" in "Before you
    start", and "The symbol after-check" in Step 4. What neither sees is a clash with a header that was not
    declared, when one side emits no symbol for it.

## A whole code base: measure first

A first run over every command of a large code base is a **measurement**. Do not resolve its list. One refused
reader stops the publication, so the list of a first run is long, and most of it repeats a few causes. What the
run is for:

- **Does the front end read every command** (Part A of the first look, on the whole database): the number of
  commands, how many parse, and the error classes of those that do not, as `counts.py` prints them.
- **Time and memory**: the wall time of each phase and the largest resident memory of any process. Take them
  from the summary and the log; for the top process use `/usr/bin/time -v` in front of the command of Step 1.
  Since v0.14 `counts.py --run-times` prints the seconds of each step and the size of the top process
  ("While it runs" in Step 1): send its output.
  Give `-j` the cores you have and `--memory` what all workers together may use.
- **`--memory` on a large machine** (new text in v0.15). `--memory 9G` in the commands of this file is for a
  machine of 8 cores. The number is a budget for the **workers together**; the run's own process is not
  counted in it, and it grows with the number of units (about 9 GiB at 1,200 units of a large open-source
  code base, before v0.15's savings). So give: the machine's memory, less the run's own process, less
  room for the file cache and whatever else runs there. A worker of a verify step took 2 to 4 GiB on
  large units: if your number is under `-j` times 4 GiB, give a smaller `-j` too. Too small a number does
  not fail the run, it makes it slow: workers that pass the budget together are stopped and started
  again, and a unit that was stopped three times runs **alone** while all others wait (the step then
  shows one worker for a long time). The first verify step of a run is the one at risk, because it has no
  measured sizes of its own kind yet.
- **`--judge-rounds 3` for such a run** (new text in v0.15). After its first judgment a run may judge again
  (other spellings for refused places, a further plan), and each judgment is a whole verify step. In the
  runs of the status line above every pass ended by itself after two judgments. Three leaves one in
  reserve and bounds the time; do not give less than 3, because half of the number is kept for the
  spellings that are tried late, and with 2 the first two judgments are not those of the default. If the
  summary then says `judged_control.stop` `budget_exhausted`, the list is written and may be incomplete:
  send its counts as they are.
- **The plan**: entities proposed to move, and those that stay, by rule (the census in the log).
- **The causes**: `conflicts root_label`, `conflicts root_class`, `conflicts kind`, `blocked_readers_distinct`,
  and who decided. Not the items themselves.

If it runs out of memory or of time, that is the result: stop it with SIGTERM (never SIGKILL the top `slip`
process), and report the step it was in and the times of the steps before it (`counts.py --run-times`, which
a run stopped by SIGTERM still writes), the last `wall` and `peak_rss` lines and the size of the store. If a
command does not parse, the pass stops before judging: report Part A's counts, take those commands out as
"Between A and B" says, and run the pass on the rest.

**Look for `read in this process` in the log.** If something that was planned to move stays in the image
after all, the readers of its declarations read their definition sets again (the step `definition sets,
re-read <n>`). The workers do that, as many at once as `-j` and `--memory` allow. The log has
`slip: definition sets: re-read <n> of <m> readers in <s> s, at most <k> at once`, and after it, for each
reader whose worker left no answer,

```text
slip: definition sets: read in this process: <file>: <why>
```

Its worker crashed twice (`the worker ended without answering …`) or did not start, was stopped at the memory
limit (`killed: resident size … exceeded the cap of …`) or at `--observer-timeout` (`killed: exceeded the
observer timeout of …`), or could not write its answer; or the answer cannot be read (`its answer: …`).
Since v0.14 the run then **reads that reader itself**, in the top process, with the call that a worker
makes, and takes what it answers. **The result of such a run stands**: exit status, list, patch and summary
are those of a run in which every worker answered. (In v0.13 the line was `not re-read`, the run went on
without the answer, and its list was not to be trusted.)

What these lines cost is time, and nothing is wrong with the result. The run reads such readers one after
the other, after the jobs of the step, with no memory limit and no time limit of its own; `<n>` of the line
above leaves them out. A few such lines need nothing. **Many of them say that the memory budget or
`--observer-timeout` is too small for this machine**: the step is then slow, as it was before v0.13, when
the top process read every such reader. Give `--memory` more or `-j` less (or `--observer-memory` more, if
you set it), or a longer `--observer-timeout`, in the next run. A reader that never ends holds the run: stop
it with SIGTERM and report the step. Report the number of these lines and the causes by word (memory,
timeout, crash, not started, answer), without the paths.

The words `not re-read` are no longer in the tool. A log that has them is of v0.13: update, and run again.

**Cut a large database into sections.** A pass reads every unit several times and plans every place where a
moved name is written. Measured on open-source code with 4 to 8 workers: 100 to 170 units take 13 to 26 minutes when
their code is of one library; 150 units that include large headers of a neighbouring component were not done
after two hours, almost all of it in the plan step, and the pass was still planning when it was stopped. The
cost is per unit and differs by a factor of ten between units. So start with a section of 100 to 200 commands
that build one library and its tests, with the rest read-only, take its time per unit, and then choose the
size of the next.

**A pass that is stopped leaves no final list.** The final list is written when the pass ends. Since v0.18
each judgment that ended leaves its own list in `rounds/` (`conflicts.judgment-<k>.json`; see "If something
fails"), so a pass stopped after its first judgment is no longer lost. Since v0.14 a stopped pass
also leaves `rounds/run.log`, whose last line is `slip: interrupted in [<step>] after <s> s`, and
`rounds/run-times.json` with the steps it had done: see "While it runs" in Step 1. (Before v0.14 the log was
empty until the end, and progress showed only in the time stamps of the files under `$OUT/store/runs`.) Leave
out `-j` on a machine where a job server sets the number of workers.

The number of blocked readers of such a run is an upper bound. In v0.11 the readers of limits 6 and 12 are no
longer blocked (limit 6 with its line), so a run of v0.10 over the same commands is not comparable: run the
measurement again, with a new output directory.

## A gap is a defect of the tool

Each `gap` is worth more to the tool than to your migration. For each class and kind of gap report:

- the class, the kind, the number of items and of readers they block;
- for the most frequent ones, a **minimized, standalone C++ program** that shows it: one file, a small `OLD` and
  `NEW` namespace, every identifier renamed, nothing of the code base left. Check that the build's compiler
  accepts it, and that the one pass on it alone gives the same class and kind;
- its compiler flags, without paths, and what you did to go on (an edit around it, or nothing).

**Report every `digest_unknown` first.** It means that the front end cannot judge a unit at all, and each
reason is one piece of work for the front end. Send the number of readers
(`records_accept_digest_unknown readers`, `conflicts kind digest_unknown`), the reason from the item's message
with every identifier and path replaced, and a minimized program.

The `report` field of an item holds paths and names. Do not send it from code that is not public.

## The report, in this order

Counts only. After each run, before the next one removes the list:

```bash
python3 "$K/counts.py" --summary "$OUT/summary.json" --conflicts "$OUT/rounds/conflicts.json" \
  --run-times "$OUT/rounds/run-times.json"
```

Leave out `--conflicts` for a run that published, and `--run-times` for a run that wrote no such file. Read
the output before you send it. `--run-times` (since v0.14) prints the step times, in milliseconds and MiB,
with a fixed word for each step:

| Line | Is |
|---|---|
| `run_times end …`, `run_times exit_status` | how the run ended: `exit` with its status, `failure` or `interrupted` |
| `run_times last_step <step>` | the step the run was in at its end |
| `run_times wall_ms`, `run_times top_process_peak_mib` | the time of the run, and the largest size of the top process |
| `run_times steps` | how many steps the run took |
| `step <step> times`, `wall_ms`, `top_process_mib` | for each step in the order of the run: how often the run took it, its time, and the size of the top process at its end. A step with a number (`judgment 1`, `judgment 2`) is one group: the times added up, the largest size |

The memory of the workers is not in this file: it is in the lines `phase … peak_rss_mib` of the summary.

The lines that begin with `conflicts` are:

| Line | Is |
|---|---|
| `items`, `root`, `later_error` | items of the list, and how many are roots or later errors |
| `label`, `class`, `kind`, `state` | items by each of these. A word the script does not know is `other` |
| `readers …`, `blocked_readers_distinct` | readers of the first judged result; those that are blocked, each counted once |
| `blocked_readers_summed_over_items` | the items' reader counts added up. A reader under two items counts twice |
| `decided_by_…`, `not_decided` | who decided, as in Step 2 |
| `run decided_by_…`, `digest_table …`, `decided_by_digest_as …` | the same from the summary, and the records' verdict against the digest's, for every reader |
| `refused_over_records readers`, `records_accept_digest_unknown readers` | readers that the records accept and the digest does not |
| `waived_name_text …`, `accepted_spelled_text …` | readers and rows of the accepted texts (limits 6 and 12) |
| `run openings_not_written` | the blocks of limit 13 |
| `ready_step …`, `ready_step_workaround …` | items with a usable line, by kind of step. An item can have several |
| `without_ready_step` | items that no line resolves |

1. Machine, compiler version, Slip's `--version` line and commit.
2. Part A of the first look, if it is new: the counts.
3. For each run: exit status, wall time, and the counts, with the step times (`--run-times`) and the number
   of `read in this process` lines with their causes by word.
4. For each turn: how many `rename` and `stay` steps you used, and the reason for each stay in a word;
   how many renames were refused and with which of Slip's words; how many places were written unjudged or
   left; **the edits by hand** (for each: the shape in general words, why Slip had no step, places and files);
   and, apart from those, **the defects of the tool that you edited around** (for each: class and kind of the
   item, the minimized program).
5. The end: published, or where it stopped. If published: build, link and tests of the patched copy.
   Also the symbol after-check: its exit status, the symbols and entities that the move added for each class,
   and what they were (two entities, or one). And the added units: units, headers in, headers dropped.
6. The gaps, with their programs.
7. Every place where this procedure was wrong or unclear, with the form that worked.

## If something fails

| What you see | What to do |
|---|---|
| `stop_reason` `fold_error` | a unit does not parse (`observer_errors`), or a `stay` line is bad: see Step 4. Anything else under that word is a defect: report the text of the `fold_error` with every name replaced. Since v0.13 a unit that parses and that Slip refuses to plan never ends here, whatever the reason: it is an item of the class `plan` |
| the first line of the output is `plan gaps <n>: nothing can be published` | the list has items of the class `plan`. Report each message with every name replaced, and a minimized program. For `lookup_unknown`, qualify the named call by hand (Step 2). Resolve the rest of the list as usual: the readers were judged |
| the pass was stopped, and there is no list | the final list is written only when the pass ends. Since v0.18 every judgment that ended left its own list, `rounds/conflicts.judgment-<k>.json` and `.txt`: read the highest with `counts.py --conflicts`, and keep the lower ones ("What a stopped run leaves" in [after-first-verify.md](after-first-verify.md)). `rounds/run.log` ends in the step it was in, and `rounds/run-times.json` has the times of the steps: see "While it runs" in Step 1 |
| every worker ends with exit 125, the log says `slip-mem-limit: … cannot modify limit`, then `fold_error` | the run was started under a hard limit of virtual memory (`ulimit -v`, or a limit the scheduler sets). Slip's workers set their own limit and cannot raise it above a hard one. Start the run without that limit, or with a soft one (`ulimit -S -v`); `--memory` is the bound to use |
| `judged_control.stop` in the summary is `readers_worse` | new in v0.18. A round of several steps made readers worse that were accepted before, and the search ended there with its list (an older version went on for hours and left none). The list's head says which image it is of, and `got worse:` names the readers and the steps of the round that they read. Report those lines with every name replaced; resolve the list as usual |
| a step says nothing new for minutes | its lines come every 30 s; a step of the top process has no count, only seconds. Look at `rounds/run.log` for the jobs that ended last and for `still running after` |
| the log has lines with `read in this process` | a worker gave no answer and the run read that reader itself. The result stands; many such lines cost time: see "A whole code base: measure first" |
| the log has lines with `not re-read` | the tool is older than v0.14: update, rebuild, and run again |
| `slip migrate run --help` says `unknown option` | this command has no help text yet. The options are those of Step 1 |
| exit status 3 at a `waive-class` line | the line needs `--outcome-digest only`, as in Step 1, and a reason that is not empty |
| `judged_control.stop` in the summary is `budget_exhausted` | the list may be incomplete. Resolve it, or run again with `--judge-rounds 80` |
| status 1 and no `conflicts.json` | look for the three stops above; also check that `--rounds-dir` was given |
| `slip rename` refuses with `not_compiled` places | the tool is older than v0.16: update and rebuild. Else see which places the log lists |
| `slip: command not found` for a copied command | write `"$S"` in place of `slip` |
| the build fails after a rename | go back to the last commit and report the shape of the error: it is a defect of the rename. Go on by "Choose", 3 |
| the build or a test fails on the published patch | **the most important finding there is.** Keep everything, and report it first |
| anything else | the table at the end of [first-look.md](first-look.md) |
