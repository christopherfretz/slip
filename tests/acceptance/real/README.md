# The acceptance suite of small programs

Each directory of `cases/` is a small program with a shape that must keep working. In each, the
namespace `legacy` moves to `acme` with `slip migrate run`. The test binary `acceptance_real` of
`slip_cli` runs every case and compares how the run ends with the case's row in `expected.tsv`.

## A case

- `src/`: the code that is owned. Each `.cpp` file is one unit of the compilation database.
- `ro/` (optional): code that is read-only. It is on the include path.
- `policy` (optional): a steps file, given with `--steps`.

## A row

`expected.tsv` has one row per case, with a tab between the fields and `-` for an empty one.

| Field | What it says |
|---|---|
| `id` | the directory in `cases/` |
| `standard` | the value of `-std=` |
| `flags` | more compiler arguments, with a space between them |
| `rounds` | the value of `--judge-rounds` |
| `needs` | what the host must have for the case: `boost`, or `-` |
| `end` | `published` (exit status 0 and a patch), `nothing` (exit status 0 and an empty patch) or `list` (exit status 1 and a list of conflicts) |
| `item` | for a `list`, its first item: `<label> <class> (<finding>)` |
| `step` | for a `list`, the kind of the first step that this item proposes, `step:<kind>`, or `step:none` |
| `status` | `ok` for `published` and `nothing`; for a `list`, why that is its end |

A `list` has one of these statuses:

- `decision`: the list is the right end. The item is a choice of the user, such as the text of a
  name in a string, and has a step.
- `limit:<spec file>`: that file states the limit.
- `owed:WP-<n>`: that work package is to cure it. `owed:unassigned`: no package has it yet.

## The rule

The suite only gets better. A test is red when

- the row says `published` and the run does not publish;
- the row says `list` or `nothing` and the run publishes. The message is `better than expected: set
  the row to published`, and the pull request with the cure also changes the row;
- the row says `list` and the first item or its step is another one. Find out why before the row
  is changed;
- a directory has no row, a row has no directory, or there is no case at all.

A row never goes from `published` to `list` to make a test green.

The front end in `slip` is the judge. The tests start no other compiler.

A case whose `needs` the host does not have is not run. Its test says `skipped: needs <what>`, and
the number of such cases is printed at the end.

## Run

```
cargo test -p slip_cli --test acceptance_real                        # all
cargo test -p slip_cli --test acceptance_real -- --exact case::p30   # one
```

`RUST_TEST_THREADS` or `--test-threads` sets how many cases run at a time; the default is one.
Boost is looked for in `/usr/include`. `SLIP_ACCEPTANCE_BOOST=<dir>` names another directory that
holds `boost/`.

To see all that a run writes, copy the case to a directory `D` outside the repository, write
`D/compile_commands.json` with the arguments `g++ -std=<standard> -ID/ro <flags> -c D/src/a.cpp`,
and run, with `--steps D/policy` if there is one:

```
SLIP_HARNESS=1 slip migrate run --db D/compile_commands.json --relative-to D \
    --from legacy --to acme --placement-assumptions --judged-control --judge-rounds <rounds> \
    --outcome-digest only --owned D/src --unobserved D/src --unlisted-readonly \
    --store D/store --patch D/final.patch --vfs D/vfs.json --declared D/declared \
    --rounds-dir D/rounds --summary D/summary.json
```

A list is in `D/rounds/conflicts.txt`.

## Add a case

1. Make `cases/<id>/src/` with a program that is as small as the shape allows and that a compiler
   accepts. An id has letters, digits and `_` only. Put what must not change in `ro/`.
2. Add its row to `expected.tsv`.
3. Run the case by its name.
