# Between two whole runs: four short checks on what the last list named

For a code base on which a run of [whole-run-again.md](whole-run-again.md) ended with a list, **before**
the next long run is started. Each check takes minutes to an hour and needs no whole run. What comes back
decides what the next run can show, so **send each check's result as soon as it is there**; do not wait
for all four. They are in the order of their worth.

The rules of the [README](README.md) hold: counts, Slip's own words, and programs minimized with every
identifier and path replaced. Update and rebuild first ("Updates" in the README), and say the commit.
Everything here reads; nothing is resolved and no checkout is edited.

A check "on a few commands" uses a database that holds only those commands. `FILES` are the ends of the
main files' paths:

```bash
python3 - db-b.json "$OUT/few.json" dir/one.cpp dir/two.cpp dir/three.cpp <<'EOF'
import json, sys
db = json.load(open(sys.argv[1]))
want = sys.argv[3:]
keep = [e for e in db if any(e["file"].endswith(w) for w in want)]
json.dump(keep, open(sys.argv[2], "w"), indent=1)
print(len(keep), "commands")
EOF
```

Then the command of Step 1 of [up-front.md](up-front.md) with `--db "$OUT/few.json"`, the options and the
steps file of the long run, and a scratch `OUT` with a new `--store`. Such a run is a closed world of its
own: its list can have items that the whole run does not have (a declaration whose other readers are not
there). In each check only what the check names counts.

## 1. A relative using-directive at which most readers do not parse

**Do this check if** the largest item of the last list is `gap spelling (parse_expected_namespace_name)`,
`expected namespace name`, at a line `using namespace <name>;` that stands in a namespace that moves, where
`<name>` is a relative name of a namespace of the old root whose read-only declarations stay.

From v0.20 on the first proposal writes such a directive with its full old-root name
(`using namespace ::OLD::<name>;`), and the small programs of that shape publish at the first judgment.
**Not measured yet** is the reader in which the new name is opened only *after* the directive: a file that
it reads later declares something owned inside that namespace (an alias, a static object, a class), which
moves, so that `NEW::<name>` exists in that reader, but not yet at the directive. An older version let
such readers put the new root first among the directive's forms.

a. **The small programs of that shape** (one header with the directive; one reader that includes the owned
   declaration after it and one that does not; the variants with a reader that has a using-directive of
   the old root before the header, with a second header of the same kind, with and without a collision of
   declarations in another unit): each with `--judge-rounds 1` and with `--judge-rounds 3`.
b. **On the code base, a few commands**: one or two of the readers in which the new name is opened after
   the directive, and three in which it is not. Once with `--judge-rounds 1`, once with `--judge-rounds 3`.

Send for each run: published, or a list; the number of judgments; **the text of the directive's line in
the patch** (or in the last image, if nothing is published), with the roots written `OLD` and `NEW` and
the name as `<name>`; the head line `why the search stopped: …`; and whether the list still has an item at
that line (its kind words).

If b publishes, or its list has no item at the directive, the cause is gone for the next run without any
edit. If not, the way around it for the next run is an edit by hand (its own commit, logged): move the
owned declaration out of the namespace whose other declarations are read-only, so that no reader opens
the new name after the directive.

## 2. The readers that a round of steps made worse

**Do this check if** the last run ended with `judged_control stop readers_worse` (`got worse:` in
`conflicts.txt`, `conflicts got_worse …` in the output of `counts.py`).

A step that makes a reader worse is a defect of the tool, and in the versions up to this one it ends the
search with judgments left. For each reader under `got worse:` (three at most):

- the lines of its steps (the place's form and the spelling that the step writes), every name replaced by
  its kind (a class, a function, a namespace, a macro);
- the reader's first error in the image of that round: the kind and the message, names replaced;
- whether another reader of the same file accepts the same step (then the spelling is right in one place
  of the program and wrong in another), or none does;
- **a minimized program**: the smallest source in which that spelling at that place makes a unit fail that
  parsed before. Run it as the small programs are run, with `--judge-rounds 3`, and send its end too.

## 3. The kinds of the list that have no small program yet

For every kind among the ten largest of the last list that the table at the end of
[whole-run-again.md](whole-run-again.md) does not name, and that no small program of yours shows: group
its items **by shape, not by name**, and send for each shape the number of items and of readers, and **one
minimized program**. Stop at the five largest shapes of a kind. What helps most with each:

| Kind | Say also |
|---|---|
| `sema_ambiguous_reference` | what kind of name it is, and for each of the two declarations that it finds: the root it is in, owned or read-only, and how the place sees it (an enclosing namespace, a using-directive, a using-declaration, an inline namespace) |
| `sema_undeclared_var_use` or `parse_expected_namespace_name` at the name of a namespace | where the name was found before the move (which enclosing namespace, or through which directive), and whether that namespace moves, stays, or is in both roots |
| `no member named … in namespace …` | whether the member is owned or read-only, and how the place names it (in full, relative, through an alias) |
| an error inside a header of the standard library (`invalid operands …`) | the owned or read-only type that is the operand, and the operator's declaration that the unmoved source found (a member, a function of which namespace, found by argument-dependent lookup or not) |

A program that publishes on this version although the code base's item is still there is worth sending
too, with that said: then the shape is not yet the right one.

## 4. Where the time before the first verify goes

Only if the last run's output folder is still there. `python3 "$K/counts.py" --run-times
"$OUT/rounds/run-times.json"` and, from the log, the time of day at which the run started, the survey
ended, each plan before the first judgment started, and the first judgment started and was done. Send the
output and those times; say how many plans there were before the first judgment, `-j`, and the number of
commands.

## What is not needed

Nothing on a cause that the README says is cured since the version of the last run: the next run shows
whether it is gone. The counts that the README asks for "when you send back a list" come with that run.

## After the checks

The next whole run is [whole-run-again.md](whole-run-again.md), on the version that the answer to check 1
names. A judgment is a small part of such a run's time (one verify step; the plan before the first one is
several times longer), so where the search can use them, more judgments cost little: the answer to check 2
says which `--judge-rounds` to give.
