# Wrong images from what a constraint check instantiates

67 programs that return 7 before `legacy` moves to `acme` and 50 after it, and
3 harmless controls that return 7 in both. In each one the move makes one more
function a candidate of a call `hit(t)`. Its parameter is a class that is then
instantiated earlier than before, or for the first time. The call still chooses
the same function, and the constraint still has the same outcome.

    ./run.sh <slip> [part of a name]

runs every program at C++20 and C++23, in the ordinary mode and with the site
ladders, and prints the values by clang++ 19 and g++ 14 of what is published.
It exits with 1 if an image with another value is published.

## Names

`<where the call is>.<what the instantiation does>`

| first part | the call `hit(t)` is |
|---|---|
| `auto` | in the constraint of `int h(auto t)` |
| `auto-fails` | the same, in a constraint that is false before and after |
| `written` | in the constraint of `template <class T> int h(T t)` |
| `concept` | in a concept `Hits`, used by `int h(Hits auto)` |
| `constructor` | in the constraint of a constructor `R(auto t)` |
| `equality` | in the constraint of a defaulted `<=>`, asked for the implicit `==` |
| `guide` | in the constraint of the constructor of a class template, asked for its guide |
| `plain` | an ordinary call, no constraint |

The front end gives no account of what the check bound for `auto`,
`constructor`, `equality`, `guide` and the function of `concept`
(`substitution/no-account`). For `written` it gives one.

| second part | what changes the value |
|---|---|
| `start-static-member`, `-auto-function`, `-variable-template`, `-destructor-of-a-static` | two variables start, or end, in the other order |
| `start-constructor-attribute` | two functions with `__attribute__((constructor))` run in the other order |
| `friend-*` | a friend function is defined early enough for a call that is a constant only then |
| `kept-*` | a template asks something of a class that is not complete yet, and the answer is kept |
| `harmless-start-static-member` | nothing: as `start-static-member`, and both variables write 7 |

## What was published

"wrong" is an image with 50. The builds: *main* is 3d68afcb99; *friends* is
Part A of WP-631; *start-up* is Part B of WP-631 at 5138d8c7e6; *gate* is
WP-609 at e4752d5d2c. Each entry is ordinary mode / site ladders. All 70
programs were run on the four builds at C++20 and C++23; no program differs
between the two standards.

| what changes the value | main | friends | start-up | gate | stopped by |
|---|---|---|---|---|---|
| `start-*` of variables | wrong / - | wrong / - | - / - | wrong / wrong | start-up only |
| `start-constructor-attribute` | wrong / - | wrong / - | wrong / wrong | wrong / wrong | none of the four |
| `friend-*` | wrong / - | - / - | wrong / wrong | wrong / wrong | friends only |
| `kept-partial`, `-unread`, `-vartempl`, `-deduced-body` | wrong / - | wrong / - | wrong / wrong | - / - | gate only |
| `kept-concept`, `-concept-overload`, `-noexcept`, `-auto` | - / - | - / - | - / - | - / - | all: `main` itself changes |

Main and *friends* publish nothing with the site ladders where a finding is
`indeterminate`, whether the image is right or wrong. With `plain`, and with
`written.friend-member`, there is no such finding: `slip verify` says
`verified` on main, and the ladders of main publish 50 as well: for
`plain.start-static-member`, `plain.start-constructor-attribute` and
`written.friend-member`. *Friends* does the same for the first two.

Of the 140 runs of each build, wrong images published in the two modes
together: main 116, *friends* 78, *start-up* 168, *gate* 136. *Start-up* and
*gate* have more than main because their ladders publish a reader whose only
finding is `indeterminate`.

`harmless-start-static-member` has the same findings as its wrong twin,
`substitution/unaccounted` with a written head. *Start-up* refuses all three
(`startup_order_unproven`), so a right move is lost there.

**Correction.** A first version of these results said that *friends* publishes
the start-up programs with the site ladders too. That was an older build of it,
before main 3d68afcb99 was merged into it.

## Limits

- No build with all three stops was run. That is what this folder is for.
- clang++ 19 does not finish compiling `auto.friend-template` after the move,
  so `run.sh` leaves it out there; only g++ 14 gives its values.
- The start-up order of these variables is not fixed by the standard, and the
  `kept-*` programs ask the same question of a template with two answers, which
  is ill-formed without a diagnostic. The values are what the compilers do.
