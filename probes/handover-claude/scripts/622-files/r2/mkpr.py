old=open('$BUILD/622-scratch/pr-old.md').read()
wp=open('$BUILD/wt/622/docs/wp/WP-622.md').read()
def sec(t,a,b): return t[t.index(a)+len(a):t.index(b,t.index(a)+len(a))]
place=sec(wp,"## What belongs to one declaration\n","## Cost").strip()
gap=sec(old,"## Known gap, not in this PR (WP-675)\n","## Limits").strip()
gap=gap.replace("\n","\n  ").replace("\n  \n","\n\n")
often=old[old.index("**How often code meets this.**"):old.index("**LLVM Support slice")].strip()
ORD=9;
out=f'''WP-622: keep a C-linkage entity together, and the default a call takes

## What a user gains

A migration no longer parts a function or variable with C language linkage
from its other declarations, and no longer gives a moved call another default
argument. Both changed the value of a program that was published as right, or
left it not building with GCC.

- **Now:** of 192 small programs with such entities, the judged engine
  published a wrong image for 44 on main. It publishes 21 of them right now,
  nothing for 16, and 7 are still wrong (WP-675).
- **What it costs:** 8 programs whose right image the engine published are not
  published any more. They are listed under Limits with cause and owner.

One entity, two namespaces: `extern "C" int f(int);` in `legacy` and in `acme`
is one function ([dcl.link]/7). Clang uses the one definition for every name.
GCC 13, 14 and 16 give each namespace a declaration of its own, without the
definition, constant value, attributes, friends and address of the other. When
a read-only header declares the function in `legacy` and the owned definition
moved, the image was published as verified. The definition stays now.

A default argument belongs to a declaration too ([dcl.fct.default]/4). With
`int c(int = 7);` in the root and `int c(int = 5)` in the destination, a moved
call of `c()` returned 5 for 7, with every compiler, verified.

**Main publishes this one wrong, by the judged control and by the site
ladders, and verify accepts the image.** The declaration and the definition of
a `constexpr` C function are parted: Clang gives 1 before and after, GCC 1
before and 2 after. A test of main expects it from the judged control
(`wp584_limit_a_split_constexpr_c_function_gives_another_value_with_gcc`).
Here neither mode publishes it, and the test is
`wp584_a_split_constexpr_c_function_is_not_published` with all three modes.
Measured at C++17, C++20 and C++23, the same three times:

| Mode | Main: image | clang++ 19 | g++ 13, 14, 16 | `slip verify` |
|---|---|---|---|---|
| Judged control | published | 1 -> 1 | **1 -> 2** | verified |
| Site ladders | published | 1 -> 1 | **1 -> 2** | verified |
| Ordinary | published | 1 -> 1 | 1 -> 1 | not verified |

| Mode | This branch: image | clang++ 19 | g++ 13, 14, 16 | `slip verify` |
|---|---|---|---|---|
| Judged control | none (`rejected`) | | | |
| Site ladders | none (`base_verified`) | | | |
| Ordinary | published | 1 -> 1 | 1 -> 1 | verified |

## The rule

**Each declaration of a C-linkage entity is, in the new image, in the
namespace that the rules say, and has there what it had before.** It asks
nothing about how the entity is used. Functions and variables.

1. **Verify.** The map lists the namespaces that declare the entity and the
   one that defines it. Verify works out which of them each namespace of the
   new image stands for under the rules, and compares position by position. A
   difference is a `changed` finding of the entity; no tier waives it. A
   declaration with rules for single entities only (no namespace rule, no line
   for the function) says nothing of where the function is. Then one that a
   single namespace declares before and after may have moved (pitfall N12).
2. **Digest.** The unit of an entity declared in more than one namespace
   numbers those namespaces, with the attributes, `inline`, types and default
   arguments that each has. An entity in one namespace writes what it wrote.
3. **Digest, default arguments.** The function's own unit holds the default
   bodies of all its declarations. A call whose default is not the one the
   unit writes first adds that default's digest.
4. **Declared rules.** A `stayer` of C language linkage is no longer `unfit`,
   which made every run with one `not_verified`. A line that relocates one
   such entity without a new name is refused, and the message names the line.
5. **Planner.** An owned definition whose entity a read-only file declares in
   the root is a dependency's entity and stays (S1).

No new refusal reason, gate or option. **Digest scheme 7.** An older store ends
closed (tested).

**Tree encoding 5, closing a gap of WP-602.** The unit of a function holds what
a using-declaration in a block names; the tree of the same function held only
the spelling of its qualifier. So the unit could differ while no node of the
tree did. The tree holds the names now, for a dependent using-declaration too.
Main misses both rows `differ/_/using-declaration-of-another-*` in
`tree_spine_corpus` (2 of 14008 units), this branch none. A spine of version 4
is refused by name (tested); nothing outside `slip_digest` reads the number.

### What belongs to one declaration

{place}

## Wrong acceptances

**The bug class: a count over matched rules read as a statement about every
home.** Verify counted the declarations that some rule matched. A declaration
in a namespace that no rule names counted as nothing, so "no rule matched"
was read as "still where the line says". The first version of this branch
accepted a declared stayer that had moved to `beta` that way, which main
refused. The comparison of rule 1 replaces the count.

Hand-made images that main's `slip verify` accepts and this branch refuses, at
C++17, C++20 and C++23 (49 of the 100 images of `verify/wp622_cases/`):

- **A declaration in another namespace than the rules say, 20:** a mover that
  ends in `beta`, in the global namespace or stays behind, also nested; a
  mover that joins a declaration; one of two declarations left, both elsewhere,
  one added or removed; a definition that leaves a friend's namespace; the
  same for variables; an entity of an unnamed namespace left behind.
- **What belongs to one declaration has moved to another, 27:** the definition
  or the constant value (6); attributes `const`, `pure`, `weak`, `aligned`,
  `visibility`, `section`, `deprecated` and a parameter's (10); `inline` (4);
  an array bound (2); default arguments (5).
- **One line that says a single C-linkage entity moves, 2:** refused by
  `slip declare`.

With rules for single entities only (`verify/wp622_cases/entity_lines.txt`, 16
images), main accepts 6 that are refused here: two namespaces parted or joined,
one of two that moves (3, one of them at block scope, see Limits), and this one,
which changes a value:

| Image | clang++ 19 and 22 | g++ 13 and 14, `-O0` | `-O2` | Main | Here |
|---|---|---|---|---|---|
| The `constexpr` definition and a declaration change places | 1 -> 1 | 0 -> 0 | **1 -> 0** | **accepted** | `changed legacy::w(int)` |

The same for the default a call takes, from the images of
`wrong-images/wp622/`, measured on main 01ba21a98e and here at C++20 and C++23,
values with clang++ 19, g++ 13 and g++ 14:

| Image | Values | Main | Here |
|---|---|---|---|
| `default-of-another-block`, verify: a hand image turns `legacy::c()` into `c()`, which finds the block's own declaration | 7 -> 5 | **accepted** | `changed legacy::g()` |
| the same program through the judged control: it writes `acme::c()` | 7 -> 7 | published, right | published, right |
| `default-edited`: the default is edited, 7 to 8 | 7 -> 8 | **accepted** | `changed main()`, `changed x::c(int)` |
| that image without the call | | accepted | `changed x::c(int)` |
| `default-names-another`: the default names another variable | 7 -> 6 | `derived_changed c(int)::<operands>` | `changed c(int)`, `changed main()` |
| that image without the call | | the same row | `changed c(int)` |

The unit of the function holds the defaults of all its declarations now, so
the name in one is written there and not in the unit of its operands.
`changed c(int)` covers what that row said, also where only the name differs
and the value is equal.

Not all of these change a value: `section`, `deprecated`, a default argument
no call takes, another equal closure and the join of a function that is only
called do not. The same rule refuses them.

## 192 programs, per mode

Each was migrated by main and by this branch at C++20, then sources and images
were built with clang++ 19 and g++ 13, 14 and 16 and run. This branch gives
the same at C++17 (where the program is valid) and C++23, but for one program
with ladders, for which main differs between the standards in the same way.

| Mode | Wrong on main | of these now right | now nothing | still wrong | Right on main, nothing now | Nothing on main, right now |
|---|---|---|---|---|---|---|
| Judged control | 44 | 21 | 16 | 7 | 8 | 0 |
| Site ladders | 81 | 24 | 50 | 7 | 15 | 6 |
| Ordinary | 45 | 33 | 5 | 7 | 9 | 0 |

This table is a measurement by hand, with `--closed-world`: main is
01ba21a98e, this branch the binary of 3142c82482. Product code changed twice
more after it, in ec754a8491 and c3fcba9c80. On the first, the 588 runs at
C++23 end the same. The second only asks the same question at another place;
104 programs made for that question get the same answer on both.
All 1569 runs of the binary of 3142c82482 (three modes, C++17, C++20 and
C++23) end as they did before the merge with main. The judged control was also run without the flag at
C++23: every program ends the same. The programs are a permanent test at
C++23 (`migrate_run/wp622_programs/`), with the modes that publish, the values
with Clang and GCC, the known losses and the known wrong ones. The test runs
the judged control for each of them, and the other two modes for those that
they answer otherwise and for the known wrong ones.

What went wrong on main, one program for each kind:

{sec(old,"the variable is a program beside the 184):","## Cost").strip()}

## Limits

### Published before, refused now, right image exists

Judged control. In all 8 the function is only called.

| Programs | Cause | Real code that hits it | Owner |
|---|---|---|---|
| `rd-plain` | Join: the owned definition would join a declaration that a dependency has in the destination already | A dependency that has migrated first and declares the C function in the new namespace | WP-689 |
| `rd-plain-both` | Join: the same, and owned code calls the function by its bare name too | the same | WP-689 |
| `jo-plain` | Join: the declaration in the destination is owned | A C function declared in the old and the new namespace and defined in the old one | WP-689 |
| `jo-plain-both` | Join: the same, and owned code calls the function by its bare name too | the same | WP-689 |
| `df-ro-dest-nodef` | Join with a dependency's declaration, and the owned declaration has a default argument | The same with a default argument across files | WP-689 |
| `df-ro-dest-mover-nodef` | Join with a dependency's declaration, and that declaration has the default argument | the same | WP-689 |
| `mac-plain` | Parted: one macro opens the declaration's namespace by name and the definition's by an argument, and the image moves one | A macro that writes two namespace openings in different ways | no owner |
| `ch-inline-both` | Spelling: a dependency declares the function, so it stays, and the dependency's macro writes its bare name in a function that moves | A dependency's macro that names a C function, used in owned code | comes back with WP-636 (#463) |

- **Together with WP-636 (#463):** measured on a merge of the two branches
  (all 1569 runs). The judged control publishes 53 more right programs at
  C++23, 53 at C++20 and 15 at C++17, and no wrong one that it does not publish
  here. Site ladders and ordinary mode are unchanged. Of the eight losses only
  `ch-inline-both` comes back, verified and right (14 -> 14 with clang++ 19 and
  g++ 13, 14 and 16). The other seven stay lost, for the causes in the table. In
  `rd-*`, `jo-*` and `df-*` WP-636 holds back the whole file with
  the definition, but the C function has no unit in the plan that could be
  held, and the file is rejected again. That gap is WP-689. No read-only file is
  needed for it, a first declaration outside the old root is enough: in
  `jo-plain`, with the definition in front of the declaration in `acme`, the
  function has a unit, and WP-636 publishes a right, verified image (43 -> 43
  with all four compilers). For `rd-*` and `df-*` the cause is read, not
  tested.
- **Why a join is not waived:** no record says today which declaration a use
  finds, so verify cannot tell a harmless join from one that changes a
  default. They are to be measured on real code by the target
  `tp.dependency-migrated` (WP-708), in which the dependency has moved to the
  new root first; LLVM's `support` does not have the shape.
- **Other modes:** site ladders lose 15 right images and ordinary mode 9.
- **Published, right, but moving less:** 25 programs in the engine, 26 with
  ladders, 22 in ordinary mode. A read-only header declares the entity in the
  root and its owned definition stays now; other code names it `legacy::f`.
- **`slip verify` alone, block scope:** with rules for single entities only, a C
  function that moves is refused when a function of another namespace declares it
  at block scope too: that is a second namespace. Main accepts the image, and it
  is right (pinned: `the second is at block scope`). The engine, the ladders and
  the ordinary mode are not concerned: at C++20 and C++23 they answer such
  programs as main does: a right image where a read-only header holds the block;
  in owned code such a program stops the run, before and after this change.
- **`slip verify` alone:** pitfall N38's first subject, a right hand image that
  joins, is an `xfail` now.

### Right images refused for a default argument

- An edit that drops a default argument of another namespace that no call
  takes (`differ/_/default-argument-of-another-namespace-dropped`).
- A using-declaration in a block that names another function, though the call
  takes the same default in both images
  (`differ/_/using-declaration-of-another-function-same-default`, 5 -> 5, and
  the image of the same name under `wrong-images/wp622/`, 7 -> 7; clang++ 19,
  g++ 13 and 14). Main refuses it too, because the unit holds what such a
  declaration names (WP-602). Owner none.
- A call that finds another, equal closure default after the move: two
  closures are two types (`another equal closure is taken`). Main accepts it.

### Known wrong, not in this PR

- **An array bound (Kiln WP-5811).** The front end gives a later declaration in
  another namespace the bound of the first, so an edit that adds it there is
  accepted. Pinned in `verify/wp622_cases/known_wrong.txt`.
- **Which declaration a use finds (WP-675).** {gap}

  This program, `fd-found`, and the other six counted above are known wrong
  with g++ 13, 14 and 16 at C++17, C++20 and C++23, in all three modes, on main too.
  They are pinned as such (`wrong` rows).
- **The judges run Clang only.** The transform tests' oracle and the corpus
  judges identify and run Kiln's `clang++-19`, and Clang never tells the
  C-linkage images apart, so neither can find this class. A g++ judge needs an
  identity rule for that driver, a translation of the compile commands' Clang
  options, and a g++ baseline for each target. The tests here run g++
  themselves.

### Other

- Ordinary mode ends 24 of the 192 programs with a `fold_error` (`unit_unknown`),
  on main too. The judged control and the ladders end none of them so. Two
  others (`tie-constexpr`, `tie-inline`) end in every mode with
  `content_key_split`, on main too: `using namespace detail;` stands in a block
  that a `stay` line keeps and in one that moves. A right image exists: each
  block keeps its directive, and a hand-made one gives 4 for 4 with clang++ 19,
  g++ 13 and g++ 14 at C++17, C++20 and C++23.
- A closure in a default argument at block scope, and any default argument at
  block scope in a function template, leave their function or file
  indeterminate, so nothing is published. So on main.
- Two declarations no translation unit sees together are not compared. Right
  for functions and variables: the entity is one symbol.
- An owned declaration that was in the destination already counts as moved when
  the entity stays. Ordinary mode publishes the right image as not verified,
  ladders publish nothing.

{often}

**LLVM Support slice**, 157 units at C++17 with `--closed-world`, this branch
against main:

| Mode | Declarations moved, main and here | Patch, main and here | Wrong |
|---|---|---|---|
| Ordinary | 2846 of 3090 | `140006d0d38d` | 0 |
| Site ladders | 3088 of 3090 | `0344d91e390b` | 0 |
| Judged control | 3088 of 3090 | `0344d91e390b` | 0 |

Of the 157 units, the ladders and the judged control leave 17 verified, 129
accepted by outcome and 11 unchanged. The runs are on @SLICE@.

## Tests

GCC programs are built at `-O2` with g++ 13 where it is on PATH, else with
g++ 14. Measured by hand, the two agree on every source and image of the
matrix, in each mode at C++17, C++20 and C++23, `-O0` and `-O2`. With
`SLIP_REQUIRE_ALL=1`, which CI sets, having neither fails the test.

Run locally on the head, whole files, all green: `migrate_run` 993,
`verify_wrong_images` 485, `verify` 352, `pitfalls` 24,
`relocate_render_verify` 766, `relocate_wraps_*` 184, 28 smaller `slip_cli`
test files 1048, the unit tests of `slip_cli` 502, `slip_digest` 1867,
`slip_verify` and `slip_model` 1019. fmt, lint and both Clippy forms pass.
`slip_refactor` was not run on this head. The hosted run is the full gate.

### Changed expectations

{sec(old,"### Changed expectations","### Mutants").strip().replace("(see Cost)","(see Limits)")}
- `wp584`, four tests, all of which the entity's finding refuses now where
  verify's other rows did:
  - `wp584_a_split_constexpr_c_function_is_not_published` was a known limit
    in which the judged control published GCC 1 -> 2. It and the ladders
    publish nothing; the ordinary image is right.
  - `wp584_a_changed_requires_answer_is_not_published` and
    `wp584_limit_a_right_image_that_verify_does_not_accept_is_not_published`
    use a function template found by argument in place of the C function, so
    that they still test what their names say.
  - Three `default-argument*` rows expect a `finding`.

### Mutants

A mutant counts as killed only where the named test is green without it in the
same tree.

| Without | Killed by |
|---|---|
| the friend's own namespace in the record | `c_homes::tests::a_home_is_the_namespace_around_the_declaration` |
| the friend's own namespace in the unit | `decl_func::tests::linkage_numbers_the_namespaces_of_a_c_entity` |
| every namespace on the way to the root, not only the innermost | `verify` `wp622_homes_of_movers` |
| the block's function as owner of its objects in a default | `expr_init::tests::a_default_argument_says_which_object_of_a_block_it_names` |
| leaving out the defaults of a declaration at block scope | `differ/_/default-argument-at-block-scope-in-a-namespace` |
| the namespace of a default | `differ`, `decl_func::tests::linkage_keeps_what_belongs_to_one_declaration_at_its_place` |
| the parameter of a default | the same unit test |
| the row for a default that is not the unit's | `differ/_/default-argument-of-another-block` and four more |
| the test that leaves it out where the two are equal | `equal/_/default-argument-of-another-block-equal` and two more |
| the cause that a default brings to that row | `indeterminate` |
| a unit state of its own for a default | `differ`, `equal` |
| the C linkage test of the planner's cover | `wp622_programs_dependency` |
| the comparison of the namespaces before the way out that equal sums have | `gstr` `wp622_equal_sums_with_a_macro_body_and_a_c_function_of_two_namespaces` |
| the answers of the macro bodies where only the namespaces differ | the same |
| the entity's own rule where no namespace has one | `slip_verify` `s4_6_an_entity_that_no_line_speaks_of_may_move` |
| the namespace rule in the same test | `verify` `wp622_homes_of_movers`, and that unit test |
| the names of a dependent using-declaration in the tree | `slip_digest` `attribution_differ_corpus_zero_misses` |
| a kept declaration as a line of its own | `verify` `wp622_homes_under_rules_for_entities_only`, and that unit test |

18 of 18, two of them by a unit test only. Limits of this:

- The entity's own rule is held by a unit test only: without it the
  `wp622` programs of `verify` still pass.
- The parameter of a default is held by a unit test only. No program was found
  in which it alone tells two images apart that a call could tell apart:
  defaults fill the parameters from the right, and a later declaration holds
  those it inherits, so their number and order already say it.
- `other_default` leaves out a declaration at block scope before it asks
  whether the function is instantiated. No test needs that: such a file is
  indeterminate for another reason. The comment there says so.
- In `verify_job.rs` the unit lists of the equal groups and the answers of the
  macro bodies can be written in either order: neither reads what the other
  writes. Swapped, all is green.

## CI cost

CPU of the new migration tests with their compilers, user and system, one run
each. The first version ran every program in all three modes; now the site
ladders and the ordinary mode run only for the programs that they answer
otherwise than the judged control, and for the known wrong ones. The load of
the machine differed between the two runs.

| Test file | CPU s, all modes | CPU s, now |
|---|---|---|
| `wp622_programs` | 576 | 304 |
| `wp622_c_linkage` | 157 | 174 |
| `wp622_defaults` | 55 | 72 |

**Product:** verify parses a reader again only where its sums are equal or
undecided and the namespaces of a C-linkage entity differ, and such an image
is refused. No figure for the hosted run of this head yet.

🤖 Generated with [Claude Code](https://claude.com/claude-code)
'''
open('$NOTES/622-files/pr.md','w').write(out)
