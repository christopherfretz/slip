# Onboarding: procedures for trying Slip on a code base

This branch is Slip's `main` of 2027-01-02 (every unit reviewed on its own) plus this folder.
Start with [first-look.md](first-look.md) to build and try it. To run a migration, go on with
[up-front.md](up-front.md).

| Procedure | What it answers |
|---|---|
| [`first-look.md`](first-look.md) | Does Slip's front end read this code base, and what stops a first namespace migration run? Read-only. |
| [`up-front.md`](up-front.md) | A namespace migration in one judged pass: it publishes, or it lists what is in the way; you resolve the list by steps and run again. **A rename edits the checkout.** |
| [`after-first-verify.md`](after-first-verify.md) | What a long run found once its first verify step ended, read from its output folder while it goes on or after it was stopped: counts and times only. Read-only. |
| [`whole-run-again.md`](whole-run-again.md) | A further run over a whole code base, after one that ended with a list: the settings, two short checks before it, what to watch, what to bring back, and the causes this version knows. A measurement; nothing is resolved. |
| [`between-runs.md`](between-runs.md) | After a whole run that ended with a list and before the next one: four short checks (a few commands or small programs each) on what the list named, and what to send back from each. Read-only. |

Scripts used by the procedures are in this folder:

| Script | What it does |
|---|---|
| `mkdb.py` | writes a changed copy of a compilation database (`--add=WORD` puts a word into every command) |
| `mkwhich.py`, `which.cpp` | show which standard library the front end reads |
| `added-units.py` | writes source files that only include a linked library's headers, so that a run sees the library's names |
| `same-names.py` | lists the symbols that your objects and the libraries you link both define, and those that the move added |
| `gxx-wrapper.sh` | removes the front end’s GCC directory option before calling the build compiler |
| `counts.py` | prints the counts of a census and of a run, and the times of a run's steps, with no path, name or source text |
| `counts_test.py` | checks that |

## Rules common to every procedure

1. **Read-only unless the procedure says otherwise.** Slip writes only into the directories it is given.
   `up-front.md` says otherwise for one command, `slip rename --write`.
2. **Reports about code that is not public hold no identifying text**: numbers, Slip's own words, compiler
   and library versions, and error texts with every identifier and path replaced.
3. **Report problems as observed.**
4. Say which commit you ran: `git rev-parse HEAD`.

## Updates

For an existing checkout of this branch, update the front end to the
revision named by the new checkout before rebuilding. Run these commands
from the top of the Slip checkout.

```bash
git pull --ff-only
git submodule update --init kiln
cargo build --release -p slip_cli --bin slip
./target/release/slip --version
git rev-parse HEAD
```

**Added 2027-01-02, to v0.23 (the tool is unchanged; nothing to rebuild).** A new procedure,
[between-runs.md](between-runs.md): what to check, in minutes and without a whole run, after a whole run
ended with a list. Do its checks in their order and send each result when it is there. Check 1 decides
whether a relative using-directive at which most readers did not parse is gone on this version; check 2
asks for a small program of each reader that a round of steps made worse.

**v0.23, 2027-01-02.** Update as above (the front end's revision is that of v0.22), rebuild, and use a new
output directory with a new `--store`. **No option is new, removed or renamed, and no default changed.**

What differs:

- **The known defect of v0.22 is cured.** Two of your own files that no translation unit reads together,
  one declaring `old::k` and the other a different `new::k`: the run now ends with a list, and the list has
  one item `collision/declaration` (reason `ownership_merge`) for the name that moves. Its `message` names
  the file of the other declaration, and its steps are `rename` and `stay`, as for a declaration in a file
  that is not owned. Nothing is published. The defect was in every earlier version that judges with
  `--outcome-digest only`. **If owned files of yours already declare names in the new root, run a result
  that an earlier version published again with this one before you rely on it.**
- **What it refuses more than it has to.** The rule goes by the name. Right code that is refused when both
  files are owned and no unit reads both: the same alias in both roots (`using T = int;`), a concept of one
  name and text, a class that is only forward-declared in both, and enumerators of one name in unnamed
  enumerations. Each is one item with `rename` and `stay`. None is in our own trees, so we do not know how
  many real code has: when you send back a list, say how many items have the reason `ownership_merge`
  and what kinds of entity they name.
- **One clash can show as two items.** Where some unit reads both names, one of them only as a
  declaration, the list has the item of that unit (reason `digest_unknown`) and the item of the image
  (`ownership_merge`) for the same two declarations. One `rename` or `stay` resolves both. The next
  version lists one.

Still without an end in the front end of this version: the records of v0.22's first point.

**v0.22, 2027-01-02.** Update as above (**the front end's revision changed**: do not skip the
`git submodule update` line), rebuild, and use a new output directory with a new `--store` (a store of an
older version is not read as equal). **No option is new, removed or renamed, and no default changed.**

What differs:

- **A translation unit that the front end could not read.** Constant objects that point at each other
  through tables of addresses, as generated tables of records do, made the front end of v0.19 to v0.21 end
  with a stack overflow or run for minutes; such a unit had no verdict. It is read now. Still without an
  end, in this version: three or more constant records *in a namespace* that hold each other's addresses
  directly (`const N a = {&b, &c, int(d)};` with `d` a constant of a floating type). If a unit of yours
  does not end, send back the smallest such table; its cure is in the next front end.
- **Items of open places name every reader.** `readers.all_readers` is in these items too (v0.21 had it
  in every other item).

**A known defect of this version and of earlier ones, cured in v0.23 (above), with
`--outcome-digest only`: a clash
between two of your own files that no translation unit reads together is not seen.** If one owned file
declares `old::k` and another owned file declares a different `new::k` (a function, a variable, a class),
and no unit includes both, the move makes them one name: each unit's outcome is equal, the run publishes,
and the program links two definitions as one (or does not link). Where the other declaration is in a file
that is *not* owned, the run refuses as it should (`collision/declaration`, `ownership_merge`). Two
definitions that the linker cannot merge (a plain variable, a function that is not inline) fail the link,
so you see them; two inline functions, inline variables or class members are merged silently. **No step of
this version finds the silent case**: the symbol after-check compares your objects with the libraries, not
with each other. v0.23 refuses such an image by itself. If owned files of yours already declare
names in the new root, run a published result again with that version before you rely on it.

**v0.21, 2027-01-02.** Update as above (the front end's revision is that of v0.20), rebuild, and use a new
output directory with a new `--store`. **No option is new, removed or renamed, and no default changed.**

One thing differs in a run: **a place in an included list file that one translation unit reads twice has an
answer.** A line of a `.def` or `.inc` file that is included in two class bodies (or through two headers or
two macros) was a place without an answer: each reader accepted what it read, and the image as a whole was
refused, with a wall of record rows (v0.19) or with items of open places (v0.20). Such a place is now one
place with all its readings, and the run judges it like any other. Left as items of open places, a refusal
and never a wrong image: a unit in which one more reading of the line finds a member, a nested type or a
local name of its own class beside two readings that find the namespace's; and a unit that reads the line
twice where another unit reads it only as a member of its class. The smallest program that shows one of
them is what to send back.

**v0.20, 2027-01-02.** Update as above (**the front end's revision changed**: do not skip the
`git submodule update` line), rebuild, and use a new output directory with a new `--store` (a store of an
older version is not read as equal). **No option is new, removed or renamed, and no default changed**: the
commands and the steps file are those of v0.19.

What a run does differently:

- **A reader that had no verdict in every run.** Two parses of one translation unit could record the value of
  a constant array with two types that differ only in `const` (`int[3]`, `const int[3]`), by the order in
  which they evaluated. Such a reader ended as `gap unattributed (no_verdict)` however often it was judged
  again. The value is now digested by its bounds and its element, and the parses that are compared have the
  same options. Left, as a refusal and never as a wrong acceptance: a constant pointer that designates such
  an array.
- **An `asm` statement that the move only shifts** is no longer a difference (`digest_different`, `equal in
  core but for position`). Left: an `asm` operand that is its own line number.
- **A `using namespace` inside a namespace that moves, whose written name no longer finds its namespace from
  the new place**, is written with the full name (`using namespace ::old::inner;`) in the first proposal.
  Before, the image did not parse once, and the directive cost a judgment. Known limit: two readers of one
  header beside a namespace of that name that the destination already has can still need a second judgment
  (a list with `--judge-rounds 1`, published with 2).
- **`waive-class name-text` counts for each reader.** The line was applied once, at the end, and only if the
  lines of the steps file accepted every refused reader: with one other reader refused, each reader of the
  class kept its item and the item offered the line that the file already had. Now a reader that the line
  accepts is accepted when it is judged, in every judgment, and the list has only what is left.
- **The open places are in the list.** Where each reader accepts what it reads and the image as a whole is
  refused, the places that no reader's record answers are items now (`proof`, `slot`), one for each file
  and answer, also beside other items: the number of places, the first lines, the names with their counts,
  and the readers. The first line of `conflicts.txt` ends with their count, and `summary.json` has them
  under `conflicts.open_places`. Such an item offers no step: it is a hand edit, and the smallest program
  that shows it is what to send back. The one known cause, a place in an included list file that one
  translation unit reads twice, was still in v0.20; v0.21 cures it (above).
- **Every reader of an item is in the JSON.** `conflicts.json` and each `conflicts.judgment-<n>.json` have
  `readers.all_readers`, sorted, beside the count and the first names. The text of a list is unchanged. The
  items of open places have the key from v0.22 on.
- **A step for a mover that only the notes of an error name.** Where the move makes a call ambiguous or
  lets it find another function, and the name of the call has no other spelling, the item now offers
  `stay` for each moving declaration that a note of the error is at (marked `workaround`, after the item's
  other steps). Before, such an item could be without any step.

**Two parts for v0.19, added 2027-01-01 (late): "Declare what you link" and "The symbol after-check" in
[up-front.md](up-front.md)**, with the scripts `added-units.py` and `same-names.py`. No source of the tool
changed: `git pull --ff-only` for the files, and **do not rebuild** a build of v0.19. They are for a move into a
namespace that libraries you link already use: a library whose headers no unit of the database reads is
invisible to a run, and a moved entity can then get the name of one of its entities without any diagnostic.
The first part shows the run those headers (as units that nothing compiles and nothing moves), so that such a
name is listed with a `rename` step. The second is a check of the built objects after every published result.
`same-names.py` was tried on real objects. The four commands of the first part were run with `slip` as they are
written, with the tool of v0.20: each does what its sentence says.

**v0.19, 2027-01-01.** Update as above (the front end's revision is that of v0.18, so the
`git submodule update` line changes nothing), rebuild, and use a new output directory with a new `--store`.
**No option is new, removed or renamed, and no default changed**: the commands and the steps file are those
of v0.18, and [whole-run-again.md](whole-run-again.md) holds as it is written. [up-front.md](up-front.md)
has a new part, "What each step is", under "While it runs": read it once before a long run.

What a run does differently:

- **File-local declarations that a read-only macro writes into your namespace go with their users.** A
  macro of a read-only header can write an unnamed namespace, a `static` function or variable, or an
  unnamed enum into an opening of a namespace that moves. Before, these always moved; a user that stays (by
  a `stay` line or by a rule) then no longer found them, and the run ended with `use of undeclared
  identifier` and no step. Now they move if every user moves, and stay if every user stays. With users on
  both sides the run ends with ONE item, `macro_locals_split`, that names the declarations and the users
  of each side. Its step is a `stay` of the users that would move; a second call of the macro in the other
  part is a hand edit, and the item says so.
- **The list says which spellings were not tried.** Where the move hides a plain name or makes it
  ambiguous, the tool has a late spelling (`::name`, or the full path). It tries that only after a judgment
  refused the name, and only while `--judge-rounds` leaves room: with 3, once. An item whose place still
  has such a spelling says `not tried: …` and offers the step `rerun`. **Take that step before a hand edit
  or a `stay`:** the same command with `--judge-rounds 5` or more (the default is 40). If the next list says
  that every spelling was tried, its first step is the way.
- **An error at a name that the image keeps is the name's.** A name that found one declaration before and
  finds two after (`reference to … is ambiguous`) now gets its late spellings tried, like any refused name.
  Before, the error was put on a moving declaration that its notes name, and no number of judgments cured
  it.
- **Fewer rows in the list.** A reader whose digest is equal, and that stays refused only because something
  else holds the image, no longer shows its record rows as items: nobody can act on them. The item that
  holds the image is there as before. Who is accepted and what is published do not change.
- **A reader whose parse of the unchanged source differed once is judged again**, up to twice more in the
  same judgment, each time in a new process. Fewer items `gap unattributed (no_verdict)`. A reader that
  differs in every parse still ends without a verdict; one cause of that kind is known, in the front end,
  and its cure comes with the next version.
- **A kept `using namespace` of the old root.** The tool keeps such a directive in a reader for a namespace
  that is found through it only if that reader itself declares something that stays there. Before, one
  stayer anywhere in the code kept the directive in every reader, and a kept directive that names nothing
  any more ended in an error.
- **The first judgment starts more workers under the same `--memory`.** Its estimate of a unit is closer,
  and it learns from the jobs that end. Results are equal byte for byte.

Two things to know when you read a list of this version:

- **A wall of record rows, or a list whose head says that each reader accepts what it reads and the image
  as a whole is refused.** That is most likely ONE known gap: a place in an included list file (a `.def` or
  `.inc` section) that one translation unit reads twice, through two headers or two macros. From v0.20 the
  places are items of the list (above); in v0.19 they are only in `summary.json`, `unpublished.slots`. Send
  back the line `why the search stopped: …` of the list's head and the count of the places, and by count
  the files that they are in. A hand edit that gives each reading a section of its own cures it; the tool's own cure is in
  v0.21.
- **Keep only the stays that are truly yours.** A `stay` line taken from an older list to get past a gap
  holds its entity back, and everything tied to it (`stay_spreads`). Start this version's run with the
  `stay` lines for what must keep the old root, and no others.

**v0.18, 2027-01-01.** Update as above (**the front end's revision changed again**: do not skip the
`git submodule update` line), rebuild, and use a new output directory with a new `--store`. A store of an
older version opens without an error, but no result in it is used again (the digest's scheme changed), and
a precompiled header that an older build of the front end wrote is void. **No option is new, removed or
renamed, and no default changed**: the commands and the steps file are those of v0.17. For a run over a
whole code base read [whole-run-again.md](whole-run-again.md), **rewritten for this version**: two of its
five settings are gone, and its table says for each known cause whether it is gone or left.

What a run does differently:

- **A run ends by itself with its list when a round of steps makes readers worse.** Before, the search
  then built one whole image for each step of the round, none of them judged, with no bound: hours on a
  large run, and a run stopped there left no list. Now that round is the last. The run ends on the image
  that more readers accept, with `judged_control` `stop` `readers_worse`, exit status 1 and the list. The
  list's head says `why the search stopped: …`, and `got worse:` names the readers and the steps of the
  round that each read. `--back-out` still takes such a round apart.
- **Every judgment leaves its own list**: `conflicts.judgment-<k>.json` and `.txt` in the folder of
  `--rounds-dir`, written before the search goes on, complete in its items. A stopped run is no longer
  lost: read the highest with `counts.py --conflicts`.
- **A reader without a verdict no longer ends the search.** The others are judged on and later judgments
  are taken; nothing is published while one such reader is left, and it has one item
  (`gap unattributed (no_verdict)`). Leave no unit out for this reason.
- **The list under the digest has one item per cause**, with every reader of the cause in it
  (`readers: <n>`), where it had one item for each finding of the records. An item that no step helps says
  `step: none, a gap of the tool (<what>)`, and the head counts them: `items without a step: <n> of <all>`.
  A `stay` is proposed only where it can help. **The ids of items are new**: an id of an older list does not
  match.
- **Stays that hold others come first**: one item `gap stay (stay_spreads)` for each entity that stays by
  a rule of the tool and keeps others with it (friend lines, shared text), the one with most followers at
  the top. The summary has `stay_roots_total` and `stay_followers_total`.
- **The front end digests more**: a weak reference to a name that is not declared (libstdc++'s thread
  header on an older C library: the macro `-D_GLIBCXX_GTHREAD_USE_WEAK=0` in the commands that Slip reads
  is **no longer needed**); an index sequence of a dependent length in a signature; an unnamed class that
  its first variable names; an empty `asm` statement; a kept specialization in an unnamed namespace; a
  `stay` of an entity in an unnamed namespace.
- **More is written**: a `using namespace` of the old root where the destination is populated (retargeted,
  decided by the directive's own readers, and kept only by something that stays IN its namespace, no longer
  by an entity of the destination that a using-declaration of the old root names; inside a function at the
  second judgment); a namespace that is
  reopened with a using-directive or a `static_assert` in it; file-local declarations that a read-only
  macro writes into an owned opening; a declared-only `extern "C"` function beside code that moves; braces
  that a macro writes in an included list file; a qualified name after a line splice in a macro, or at the
  start of a continuation line, **also where the macro is used inside the namespace that moves** (the
  largest cause of the last whole run that was still open); a base
  class and a dependent call `::old::…` in an owned macro's body; a dependent qualified call where both
  namespaces declare the entity.
- **An equal digest accepts a reader whose only differing record has no known place** (a detection idiom
  that finds one more candidate in the destination and drops it). Such rows are listed: `released by the
  outcome digest: <n> row(s) … in <m> reader(s)`. `--hold-unseen-rows` holds them.
- **Newly an item, where an older version published or stayed silent**: a qualified name outside a macro
  that a line splice cuts right after `::`; `namespace` and the old root's name on two lines joined by a
  splice (the opening did not move before, and the run said nothing); a macro whose own text says
  `::old::…` for something a read-only macro writes.
- **The verify workers keep less memory**: each holds only the rows of its own reader (measured on a
  generated program of 300 sources: the largest worker 519 -> 68 MiB). The run's own process is as before.
- **`slip rename`**: a reference in an owned macro's body is edited; a class that a friend line names
  first is accepted; a name that is also the operand of a feature test (`#if __has_attribute(format)`) is
  accepted (the "known in this version" of v0.17); where a macro also pastes an edited argument, a `report
  note:` at the place names the macro and the token it makes, with line and column.
- **`counts.py`** prints the new numbers: `conflicts items_without_a_step`, `conflicts gap_of_the_tool …`,
  `conflicts digest_reason …` (the front end's word of each reason, and the readers under it),
  `conflicts got_worse …`, `conflicts readers_without_a_verdict`, `census stay_roots_total`,
  `released_by_digest …`.
- **Text that was wrong** (found on a whole code base): Step 2 of
  [after-first-verify.md](after-first-verify.md) counted the records, which do not decide under
  `--outcome-digest only`; it now reads the judgment's own list. A run started under a hard `ulimit -v`
  fails in every worker (`slip-mem-limit: … cannot modify limit`, exit 125, then `fold_error`): start it
  without, or with a soft limit ("If something fails" in [up-front.md](up-front.md)).
- **Known in this version**: a macro whose qualified name is split between its body and an argument, and
  a splice or comment between the parts of a name in a macro, are refused: write the name whole by hand
  before the run. A string made from a moved name (`#x`) that no compiled program holds (the message of a
  passing `static_assert`, a function that no unit emits) can change without a row in
  `accepted_spelled_text`; the strings a program holds are listed.

**v0.17, 2026-12-31.** Update as above (**the front end's revision changed**: do not skip the
`git submodule update` line), rebuild, and use a new output directory with a new `--store`: a store, a
baseline or a precompiled header of an older version is void, because the front end's snapshot format changed.
The commands and the steps file are those of v0.16, and [whole-run-again.md](whole-run-again.md) holds as
written, with its five settings. **No row of its table of causes changes in this version**; the rows in work
change in the next one.

- **The top process reads and reduces a round on several threads.** Between the last reader's plan and the
  first judgment, one process used to read every reader's files on one thread. Measured on 1,224 units and
  64 CPUs: the read 272 s -> 42 s, the reduce 217 s -> 56 s. The plan files and the list are the same at any
  thread count. **The price: the top process's peak memory is about a quarter higher.** Keep `--memory` as
  it was. Send: the top process's peak, and the minutes from the last reader's end to the first judgment.
- **`slip rename` renames an enumeration.** `--kind enum` on the command line; in a steps file
  `rename legacy::Conv Conv_old enum`. Without the word an enumeration is refused, as a namespace is.
- **A rename to a fresh name is no longer refused for a whole reader because of one unrelated finding.**
  Before: a reader that includes the standard library's concepts (`<format>`, the iterator concepts) and
  has one finding of another kind that passes alone (a default argument on an explicit specialization) was
  `not_verified`, and so was the rename of any class that reader sees. Now the two acceptances are joined.
  **Do differently:** run a rename that was written from `--candidate-patch` for this reason again; it
  should be `verified_by_outcome`.
- **The front end makes and destroys a temporary whose lifetime a reference extends where the language
  says.** Before, a function with such a temporary could be left without a body in the front end's result,
  and its unit had no digest.
- **Known in this version, cured in the next:** a rename of an entity whose name is also the operand of a
  feature test in some header (`#if __has_attribute(format)`) is refused for every reader of that header
  (`records`: `the preprocessor consumed the name`). Write such a rename from `--candidate-patch` and count
  it apart.

**A procedure for v0.16, added 2026-12-31: [whole-run-again.md](whole-run-again.md)** (this paragraph is of v0.16; the file is now that of v0.18, see above). No source of the
tool changed: `git pull --ff-only` for the file and for `mkdb.py`, and **do not rebuild** a build of v0.16.
It is for a second run over every command of a code base. Its five settings: one macro in the commands that
Slip reads, against the standard library's weak references (`mkdb.py --add=…`); leave out a unit that had
no verdict; `waive-class name-text` in the steps file and no proposed `stay`; `--judge-rounds 3` with a new
store; room for a store three times as large. It has two checks of minutes before the long run, the one
reason to stop early, and a table of the causes this version knows, each marked gone or left.

**v0.16, 2026-12-31.** Update as above (**the front end's revision changed**: do not skip the
`git submodule update` line), rebuild, and use a new output directory with a new `--store`. Run
[up-front.md](up-front.md). **The command of the pass lost one word: delete `--closed-world`**, there and in
`slip plan`. The tool now has one behaviour, the one that option asked for: it answers for the builds the
database shows. A command that still passes it is refused as an unknown option. `--max-rounds` (an option
of the older search) is gone from the commands in the same way: delete it too. `--open-world` and the
command `slip migrate survey` no longer exist. For a run over a whole code base keep `--judge-rounds 3`: the
first change below needs the later judgments.

- **A `using namespace` on which the readers of a header disagree is decided by the judge.** After a move a
  namespace can be in two views: one reader of a header still has a part of it under the old root (from a
  read-only header), another has only the new one. Before, such a directive got one text, and each reader
  that it did not fit ended with an error in its image. Now the directive gets forms, in this order: the
  new name alone; the old name and the new one; what each reader's records give. The first form that every
  reader accepts is taken. If none passes, the list has ONE item at the directive (class `proof`, kind
  `using_directive`, or class `spelling` where the image does not parse there) with each form that was
  tried and how many readers refused it. **Do differently:** nothing. Send the counts of that kind.
- **A relative qualifier before a name that a macro spells is requalified** (`part::NAME` where `NAME` is a
  macro, in a namespace that moves). Before: a spelling item for each such place.
- **The plain callee of a dependent call gets the path that its definition found.** In a template that
  moves, a call `name(args)` whose arguments depend on a template parameter, and whose `name` the definition
  found in a namespace that stays (a function of a read-only header under the old root), is written with
  that path (`swab(v)` becomes `::legacy::swab(v)`). Before: a proof item for each reader of the template.
- **The target of a namespace alias that is a relative name is requalified** (`namespace a = part::sub;`).
- **One place of a macro's text that two uses read as two entities is no clash if both need the same text
  there.** Where they need different texts the list has one item of the kind `place_read_two_ways` with
  both readings.
- **A unit that the front end cannot parse is an item of the list, and the run goes on.** Before, one such
  unit ended the run with `fold_error` before any reader was judged. Now the unit is left out, every other
  unit is planned and judged, nothing is published, and the list has an item of class `plan`, kind
  `unit_not_parsed`, for the unit with the first error's text. **Do differently:** if the code's own compiler accepts the unit, send the
  error's text and the smallest program you can make: that is a defect of the front end.
- **An opening of a namespace that the plan does not write names what holds it.** The item
  (`opening_not_written`) now lists the holders: the declarations in the opening that stay for a reason of
  their own. The entities of the item are the effect, the holders are the cause: a `stay` line or a rename
  belongs to a holder.
- **A move that the front end refuses names its declarations.** An item of the kind `digest_unknown` is now
  of the declaration that the refusal names (name, file, line), with the readers that it blocks, and no
  longer one item for each reader.
- **Time and memory.** A judgment keeps only small forms of what it read. A batch of steps that is refuted
  asks its readers once for all single steps, not once for each. The first verify starts with estimates
  from the map step, so it starts as many workers as the memory allows from the first minute. A second run
  on a store maps again only the units whose stored result is stale. Plan discovery no longer searches
  linkage names. No result changes. **Do differently:** nothing; send `counts.py --run-times` as before.
- **What a text says** (no step changes): "the database must cover every build in scope" stands; the
  option that said so is gone from every command of these files.

**v0.15, 2026-12-30 (night).** Update as above (**the front end's revision changed**: do not skip the
`git submodule update` line), rebuild, and use a new output directory with a new `--store`. Run
[up-front.md](up-front.md); the command of the pass is the same. For a run over a whole code base two numbers
change: `--memory` and `--judge-rounds 3` (below).

- **The run's own process holds less.** Four of its tables held the same content once for each unit or each
  judgment, and now hold it once: what the search keeps of a judgment, the waived findings and the answers
  of the placement check, and what the judge is offered for each place. Measured on parts of a large
  open-source code base: 1.77 -> 0.22 GiB after the qualified survey (96 units), 2.06 -> 1.23 GiB at the
  start of the second map (48 units). No result changes. **Do differently:** nothing. The size of the top
  process in `counts.py --run-times` is the figure to send.
- **The plan steps are faster.** A checked plan reads the placement findings from a table the front end
  makes once for a unit. Measured on 16 large units: CPU seconds of a plan step for a unit 50 -> 28 on
  average, 282 -> 54 for the worst. No result changes.
- **A long name in a note of the verify step no longer fails its reader.** Before, a reader whose note named
  an entity with a name over 4,096 bytes ended with `invalid shard: sections.names.notes[..].name: longer
  than 4096 bytes` in both attempts and had no verdict. The name is now cut where it is stored.
- **`--memory` on a large machine, and `--judge-rounds 3`.** The budget of `--memory` is for the workers
  together and does not count the run's own process; a number that is too small makes a verify step fall
  to one worker for long stretches. **Do differently:** read the two new paragraphs under
  ["A whole code base: measure first"](up-front.md#a-whole-code-base-measure-first) and set both numbers
  for your machine before a long run.
- **Removed, because nothing in this procedure used them:** the option `--rebuilt` (a path is owned or it is
  read-only; files that the build generates and the component owns are given as `--owned`), the command
  `slip migrate survey` (the survey step inside `migrate run` is as before), and the setting
  `SLIP_TRIAL_REACH_HOLDS`, which the tool no longer reads. The commands of `first-look.md` no longer set
  it.
- **Known, and not yet in this revision.** A first verify step still estimates each worker from the size of
  its file, so give `--memory` generously. A run can still plan three times before its first judgment.
  Some list items of the class `gap` that come from a using-directive, a namespace alias or an unqualified
  call in a template are being cured in the tool: report their counts, do not resolve them one by one.

**v0.14, 2026-12-30 (evening).** Update as above (the front end's revision did not change), rebuild, and use a
new output directory. Run [up-front.md](up-front.md); the command of the pass is the same.

- **A run says where it is.** `migrate run` prints a line at the start and the end of each step, and every
  30 seconds how far the step is (`slip: [survey] 1204 of 3090, 8 running, 90 s, top process 640 MiB`); a job
  that runs for 60 s is named. The lines are on standard error, so in `migrate.log`, and with the time of day
  in `$OUT/rounds/run.log`, which is written line by line and so ends in the step in which a run was stopped.
  `$OUT/rounds/run-times.json` has the seconds of each step and the size of the top process. `--quiet`
  switches the lines off; `slip rename` has them too. **Do differently:** watch `run.log` during a long run
  ("While it runs" in Step 1), keep it local (it holds paths and names), and send the step times with
  `counts.py --run-times "$OUT/rounds/run-times.json"`, which prints numbers only.
- **Several renames in one run.** `slip rename --renames <file>` takes a file of `rename <old name> <new
  identifier> [class|function|variable]` lines, as in the steps file, and does them with one map, one image
  and one judgment. All are written or none; the log says for each line how many readers accepted it, and
  for each refused reader which lines it holds. **Do differently:** when one list gives several renames,
  put them into one file and run once (Step 3, `rename`). The form with `--from` and `--to` works as
  before; a namespace is still renamed alone, with `--kind namespace`.
- **A reader that no worker answers for is read by the run itself.** In v0.13 a re-read worker that was
  stopped at the memory limit or the time limit, crashed, or could not write its answer left a line
  `not re-read`, and the list of that run was not to be trusted. Now the top process reads that reader and
  says `slip: definition sets: read in this process: <file>: <why>`. **The result of such a run stands.**
  **Do differently:** do not run again for these lines. Report their number and the causes by word. Many of
  them say that `--memory` or `--observer-timeout` is too small for the machine: the run is slower, not
  wrong. A log with `not re-read` is of an older tool.
- `counts.py` has `--run-times`, and `counts_test.py` covers it.

**v0.13, 2026-12-30 (afternoon).** Update as above (the front end's revision did not change), rebuild, and use a
new output directory. Run [up-front.md](up-front.md); the command of the pass is the same.

- **The definition sets are read again in the workers.** When something that was planned to move stays after
  all, its readers are parsed once more. That was one reader after the other in the top process; now it is as
  many at once as `-j` and the memory budget allow. **If the log has lines with `not re-read`, a worker gave no
  answer: do not trust the list of that run.** Report the lines as counts, give `--memory` more or `-j` less,
  and run again.
- **Every unit that Slip refuses to plan is an item of the list** (class `plan`), whatever the reason, and
  every other unit is judged. In v0.12 only `unit_unknown` was; any other reason ended the pass with
  `fold_error` and no list. For `lookup_unknown` the item has the place of the call, if there is one, and says
  what lifts it: qualify the call by hand. A `rename` line that cannot be checked for such a unit no longer
  ends the run with status 3; the item says so.
- **`slip rename` takes a namespace** (`--kind namespace`), and a namespace that collides with a function, a
  class or another entity of the destination is **one** item of the class `collision/declaration`, not dozens
  of `spelling` items (limit 16). The item still says to rename by hand: use `slip rename`.
- **Fewer lookups are refused in a closed world.** Where the build's compiler also searches a namespace or a
  class that the move touches, the call is refused only if that place holds a function of the name.
- **The plan step does less work**: for functions that are only declared in the given builds it no longer
  prepares the same trial moves for each of them, and the notes of the placement checks are written once
  for each unit. No result changes.
- **A template that a library's macro writes in an unnamed namespace** moves and is judged (limit 17).
- Limit 19 is new: a member such as `std::unique_ptr<X>` with `X` completed later does not parse at
  `-std=gnu++23`. Count such units in Part A and report the count.
- `counts.py` knows the kinds `lookup_unknown`, `ordinary_lookup_unknown` and `extract_refused`.

**v0.12, 2026-12-30 (later).** Update as above (the front end's revision did not change), rebuild, and use a
new output directory. Run [up-front.md](up-front.md); the command of the pass is the same.

- **The goal of a run is a completed migration, and `stay` is no longer the way out.** Rule 2 and "Choose" of
  `up-front.md` are rewritten: use `slip rename` where it applies; where the language is in the way and Slip
  has no step, **edit the source by hand** in a commit of its own and log the edit; where Slip itself is
  wrong, report it, and count any edit around it apart; `stay` only for what has to stay. The report asks for
  the hand edits and for the defects edited around.
- **A unit that cannot be planned is an item of the list** (class `plan`, kind `unit_unknown`), not the end
  of the pass. Every other unit is planned and judged, the list is complete, and nothing is published while
  such an item is there. The output begins with `plan gaps <n>: …`.
- **A class template constrained by a concept and used with deduced arguments** no longer stops the pass
  (limit 18).
- **A first run should be a section of 100 to 200 commands**, and a pass that is stopped leaves no list: "A
  whole code base: measure first" has measured times and says where progress shows.
- Limits 16 (a namespace named like a function of the destination: rename it by hand) and 17 (a template
  that a library's macro writes in an unnamed namespace) are new. Both were met on the open-source stand-in
  at 168 translation units; with one hand edit that run published, built, linked and passed its tests, with
  no `stay` line.
- `counts.py` knows the class `plan`, the kind `unit_unknown` and the state `refused`, and prints
  `run plan_gaps`. `mkdb.py` no longer repeats `--gcc-install-dir` on a database that has it.

**v0.11, 2026-12-30.** Update as above (the front end's revision changed), rebuild, and use a new output
directory: stores of an earlier version cannot be used. Run [up-front.md](up-front.md). Its command has one
new option, and `counts.py` is new too.

- **The front end's digest judges the move, and no compiler is asked.** The pass runs with `--outcome-digest
  only`. For each translation unit the front end compares what the source and the result resolved to: every
  function that is defined or instantiated, every initializer, every class. Equal accepts, different or
  unknown refuses, whatever the records say; the records explain. The compiled comparison is an optional
  cross-check (`--cross-check-compiled`). On the open-source stand-in (a component moved into a populated
  namespace, GCC 13, `-std=gnu++23`, 104 translation units, 4 declared stays) this pass published, and the
  result builds, links and passes the same tests as before.
- **Strings made from names have a step.** `waive-class name-text "<reason>"` in the steps file accepts every
  reader in which only `__PRETTY_FUNCTION__`, a type's run-time name or a like string changes, and the run
  lists each place (limit 6).
- **Texts that the preprocessor makes** (`#x` of an argument with a moved name) are accepted by rule and
  listed (limit 12).
- **A namespace block that Slip cannot write is a list item** (`opening_not_written`) with `stay` lines, and
  nothing is published until they are declared (limit 13). A header's unnamed namespace that another file
  includes inside a namespace block no longer stops the plan.
- **A string literal directly followed by a macro name** is read as the build compiler reads it. A
  `-Wno-reserved-user-defined-literal` that was added to the database copy for this can go. Limit 14 names
  the three forms that still do not parse and asks for a count.
- **A function with C linkage declared in an unnamed namespace** no longer stops the pass with `fold_error`
  (limit 15).
- **Report first:** an item of the kind `digest_unknown`, and any refusal of the cross-check.
- `counts.py` prints the digest's counts and knows the new words of the list. Limits 6, 8, 12 and 13 of
  `up-front.md` changed; limits 14 and 15 are new.

**v0.10, 2026-12-29 (afternoon).** The tool is now Slip's `main` branch. Update as above, rebuild, and use a new
output directory. Run [up-front.md](up-front.md); the procedure is the same.

- **A first run over a whole code base is a measurement.** `up-front.md` has a new section, "A whole code
  base: measure first": what to run, which figures to send back, and when to stop.
- A rename is no longer refused because a test or a macro only **prints or pastes** the function's name.
- A call from moved code to a function of the **global namespace** that a function of the destination would
  hide is written `::name`.
- `slip rename` **leaves places that no build compiles** as they are, and lists them. `--write-unjudged`
  writes them.
- The item of a reader that the compiled comparison refuses **counts and names the symbols** that differ.
- The front end's records compare a closed set of candidates by the declaration that is denoted.
- Limits 3 and 8 of `up-front.md` changed; limits 10 to 13 are new. Limit 12 (texts that the preprocessor
  makes from a name) and limit 13 (an entity that stays without a `stay` line) are the next two changes.

**v0.9, 2026-12-29** changes how a migration is run. Run [up-front.md](up-front.md).

- **One pass and a list.** `migrate run` no longer searches for a set of entities to hold back. It judges
  the move of everything once. Either every translation unit is accepted and the patch is written, or
  nothing is written and a list of causes comes out (`conflicts.txt`, `conflicts.json`). Each item is
  labelled `conflict` (the code is in the way: someone decides) or `gap` (the tool could not write or
  prove something: a defect to report), and has ready lines for the steps that resolve it.
- **A steps file** (`--steps`) carries the decisions from run to run: `stay <entity>`, and
  `rename <entity> <new name>`, which checks that the rename was made.
- **`slip rename`** makes a rename: a class, a function or a variable gets a name that is free in the
  destination, judged by the front end's records for every translation unit.
- **`counts.py --conflicts`** counts a list without a name or a path. The first figures to report are
  `conflicts root_label` and `conflicts root_class`: how many causes there are, and how many of them are
  collisions.
- The front end's revision changed: update the submodule, rebuild, and use a new output directory.
- The parts of [first-look.md](first-look.md) that set up the build, the database and the compiler
  wrapper are unchanged, and `up-front.md` starts from them. Its Parts B and C describe the earlier way
  to run and are not needed any more.
- The limits known today are at the end of `up-front.md`. The limits listed under v0.7 below still hold
  where a reader is refused by the compiled comparison.

**v0.9, note of 2026-12-29 (midday).** No change of the tool: nothing to rebuild. A review repeated the loop of
`up-front.md` as written, on its own checkout. Three limits were added to the end of `up-front.md` (7 to 9).
The one that matters for a first run: a list can hold `gap` items that only follow a collision, so read and
report the **root** counts.

**v0.7, 2026-12-28 (evening)** cured five causes that stopped a run or
refused many readers. Three of the five parts are still in review.

- A read-only header that includes a file through a macro
  (`#include MACRO`) no longer refuses every reader, when only that
  library's own text defines the macro. Closed world only.
- A symbolic link inside a directory given as unobserved no longer stops
  a run.
- The front end takes GCC-only warning and code generation options in
  `g++` commands, and parses a constructor call form it rejected.
- A qualified name written over a line break is respelled.
- A call whose argument-dependent lookup another compiler searches wider
  no longer stops the run, unless the move touches a place that lookup
  names.

The front end's formats changed. Before the first v0.7 run, discard the
earlier tool's stores, baselines, precompiled headers, module files and
images. Use a fresh scratch directory. Repeat the parse census if the
previous tool refused any commands, since v0.7 may now read them. Then
follow [Part B](first-look.md#part-b-two-judgments) and run `counts.py`.

[Reading the result](first-look.md#reading-the-result) explains progress, symbol counts and compiler refusals.

A policy line that names an unnamed entity by its key (`@...`) is valid
only in the copy of the tree it was written for.

### Known limits of v0.7

1. **Lambda and local class names.** With run-time type information
   (RTTI) enabled, storing a lambda in `std::function` can put its type
   name in the compiled code. The same applies wherever code uses the
   type information of a lambda or local class. When the type-name string
   (`"*ZN…E_"`) changes, the compiled comparison refuses the file. The
   reason line names the enclosing function, which stays in the old
   namespace. If verify accepts the file and you have checked it yourself,
   `--publish-unconfirmed=<file>` lets you publish it. A fix is in progress
   for the next version.

2. **Printed macro arguments.** Test and assertion macros often use `#x`
   to turn an argument into a string. If the argument contains a moved
   name, the compiled comparison refuses the changed text. You can keep
   the name in place or use the same option after checking the file
   yourself. A fix is in progress.

3. **Clang on AArch64.** Clang can merge small static variables into
   `.L_MergedGlobals`. The comparison cannot yet read these definitions
   and refuses files that use them with `nothing compared defines the symbol`.
   GCC and x86-64 are unaffected. Map the compiler spelling in the database
   to an executable wrapper, for example with
   `--compiler "/usr/bin/clang++-19=$OUT/clang-no-merge"`. Use your build's
   compiler in the wrapper and add `-mno-global-merge` as shown here.

   ```sh
   #!/bin/sh
   exec /usr/bin/clang++-19 -mno-global-merge "$@"
   ```

---

**v0.6, 2026-12-28** brings the compiler comparison and its counts.
Rebuild, then follow [first-look.md](first-look.md) for the GCC wrapper,
two judgments in Part B and an optional longer run in Part C. Run
`counts.py` to report the result. Figures from earlier versions for
a populated destination are superseded.
