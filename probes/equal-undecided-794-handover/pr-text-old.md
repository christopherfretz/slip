WP-794: the compiler decides a reader that verify leaves undecided

**Not to land yet.** WP-713's last change (#496) waits until the front end names the static locals of inline functions and the functions of `thread_local` variables. This change is built on it and waits with it.

**Before landing: the count of a text's uses.** The comparison counts the uses of a changed string constant as the instructions that take its address. The code generator can take the address once for several uses in a function, on x86-64 and AArch64 (clang 19: `two("t()", "t()")` and two assignments of `"t()"` are four uses, one `lea` at `-O2` and three at `-O0`). In WP-713 verify has to accept the reader as well; here the comparison decides alone. So either the uses are counted in the LLVM text of a second compile (`-emit-llvm`), or a reader with a changed constant is held if the count cannot be shown exact. No program is known that is published wrong, no run on a corpus showed one, and it takes a trick: one function with a stringised text that changes, and a second place that flips between exactly these two literals.

At C++20 and later the headers of the C++ library have rows that the front end does not record completely. Verify leaves them undecided, so a run with ladders or with the judged control published nothing that reads such a header, although both images have the same rows.

A reader is accepted because what was found is unchanged. A record that the front end decided in both images is one proof of that. What the build's own compiler emits for both images is the other, and this change adds it.

A reader is no longer refused for undecided rows that are equal in source and image, if the judge that compiles both and compares what is emitted (WP-713) has compared and accepted that same reader in the same run. Comparison off, compiler missing, compile fails, any difference, no closed world: refused as before. `slip verify` and runs without ladders are unchanged. Contract: `spec/landed/migrate/WP-794.md`.

**What the comparison has to show for such a reader**
- Something that moved is emitted.
- Every changed text is exactly the renamed one.
- No number changed, and every changed symbol has a name from the front end (both as in WP-713).

A command that the front end does not take, and that an option releases, does not stop this: a reader is judged by its own compiled code, and a command that nobody compared is no evidence in either direction. The summary (`emitted`, and `not_taken_by_the_front_end.not_compared`) and the output list each as "not compared, released by option", with the count. Without the option it holds the image, as in WP-713.

**`--records-only`** switches the comparison off. No compiler is looked up or started, undecided readers stay refused, and what verify accepts gets no second opinion. The summary says so.

**The summary** (`emitted_readers`) counts by whose word a reader is accepted:
- `decided_by_records`: every row decided. A reader that reads no changed file is here.
- `accepted_undecided`: accepted although a row stayed undecided, by verify's own rule or by the compiler.
- `decided_by_compiler`: the part of these that only the comparison decides.
- `refused`: the rest. `decided_by_records`, `accepted_undecided` and `refused` add up to `readers`.

## Tests

In `migrate_run/equal_undecided.rs`, with the judged control ("engine") and with `--site-ladders` ("ladders"), and with clang and GCC 14, and GCC 13 where it is installed. Published programs are built from source and image, and their value is checked.

| Test (`wp794_…`) | What it shows | Standard, modes |
|---|---|---|
| `equal_undecided_rows_are_decided_by_the_compiler` | right image published; the wrong twin (7 to 50 with GCC) refused | C++20, 23; both |
| `without_the_comparison_the_reader_stays_refused` | open world, compiler missing or failing, `--publish-unconfirmed`, `--allow-not-compiled`: refused | C++23; both |
| `a_comparison_of_nothing_that_moved_decides_nothing` | nothing moved is emitted: refused | C++23; both |
| `the_library_holds_no_reader_back` | `<string>`, `<vector>`, `<memory>`: published with clang without optimisation, with GCC 13 and 14 at `-O2` | C++23 engine, C++20 ladders |
| `known_loss_wp794_a_constructor_of_the_library_with_a_condition` | the same program with GCC 13 and 14 at `-O0`: refused, see Limits | C++23 engine, C++20 ladders |
| `a_symbol_without_a_name_decides_no_reader` | a changed symbol that the front end does not name: no acceptance | C++20, 23; both |
| `a_released_command_leaves_the_comparison_its_say` | an assembler file that reads a changed header, and a program that does not say what it reads: with the options published, both named and counted; without them nothing | C++20, 23; both |
| `a_part_of_the_database_publishes_nothing` | `--only`: nothing is published | C++23; both |
| `a_constant_like_the_length_beside_its_text` | GCC: the wrong image (12 to 10) is refused, and so is the right one, because GCC does not show which text a literal is. clang: published | C++23; engine |
| `another_template_of_the_same_text` | the wrong image (7 to 50) is refused, its right twin published | C++23, GCC; engine |
| `a_reader_cured_in_the_second_image_is_published` | eight shapes with `using namespace` of a namespace that is not there yet | C++23; one mode per compiler and shape |
| `a_kept_directive_beside_undecided_rows_is_published` | a part of the old namespace stays, both directives stand | C++17 ladders; C++23 ordinary and both |
| `a_kept_directive_that_finds_another_name_is_refused` | the wrong twins | C++23; both |
| `verify_alone_still_refuses_the_kept_directive` | `slip verify` is unchanged | C++23; no run |
| `a_number_away_from_its_text_is_no_length` | 12 to 10 for another reason: refused at `-O0` and `-O2` | C++20, 23; engine |
| `records_only_needs_no_compiler`, `…_leaves_undecided_rows_refused`, `…_gives_no_second_opinion` | the option | C++23; both, the last one engine |
| `the_counts_of_a_run_add_up_to_its_readers` | one reader of each kind, in the summary and in the printed line | C++20, 23; both |
| `a_name_in_a_preferred_type_attribute_holds_back_its_file`, `…_leaves_the_other_file_free` | see below | C++17, 20, 23; both |

The last two are of the comparison itself. A class stays, and an attribute of its member, `preferred_type(kind)`, names an enumeration that moves. The front end has no record of that name, so the image does not compile with clang. With a second mover in the same file nothing is published in either mode. With that mover in a header of its own the engine publishes it alone (value 1 before and after), and the ladders publish nothing. GCC 13 and 14 ignore the attribute, and with them both movers are published, value 1 before and after.

## Tests that turned

| Test | Old end | New end |
|---|---|---|
| `wp713_undecided_rows_that_are_equal_are_accepted_nowhere` | nothing published; `unconfirmed` empty | nothing published; `unconfirmed` has one row with the comparison's reason and `release: null` (GCC: "the operand 7 became 50"; clang: nothing with a moved name is emitted) |
| `wp571_a_withheld_run_names_its_readers` | reason `finding`, kind `indeterminate` | reason `undecided`, "it reads no file that the image changes" |
| `wp584_limit_two_compilers_that_disagree_in_the_moving_namespace` | with `--site-ladders`: reason `finding`, kind `derived_indeterminate`; nothing published, for the wrong program and its right twin | reason `undecided`, "the plan is not of a closed world, and another build may use what no command here emits"; nothing published, for both. The engine row without the closed world is unchanged. New rows with `--closed-world`: see Limits |
| `wp636_a_library_without_a_digest_holds_back_only_what_its_reader_reads` | what `t.cpp` reads stays | open world: the same stays, and the reason adds "the plan is not of a closed world, and another build may use what no command here emits". New rows with `--closed-world`: `f`, `g` and `q` all move |
| `wp636_a_reader_that_became_unchanged_does_not_excuse_another` | `legacy::h(int)` stays | open world: the same ends, with the same addition to the reason. New rows with `--closed-world`: the compiler decides `a.cpp`, all three programs are published and return 7 before and after |

**Reason only.** These six run without `--closed-world`. End, movers and image are the ones of main; only the reason changed. The engine keeps its words and adds the sentence about the closed world. In the ladders the reason has another kind too, `undecided` where it was `finding`, for all six and the one below. The rows with `--closed-world` are new, in `closed_world_limits.rs`.

| Test | Old reason | New reason | New rows with `--closed-world` |
|---|---|---|---|
| `wp569_ladder_limit_the_file_of_an_explicitly_instantiated_function` | `finding`, `derived_indeterminate` | `undecided`, "the plan is not of a closed world, and another build may use what no command here emits" | published with a clang database, 7 before and after. GCC 13 and 14 reject the source, and no program was found that clang itself changes, so there is no wrong twin |
| `wp569_ladder_limit_the_files_that_include_a_refused_name` | `finding`, `indeterminate` | `undecided`, "it reads no file that the image changes" | stays refused, for the same reason |
| `wp584_limit_a_right_image_that_verify_cannot_decide_is_not_published` | `unsupported TypeView/VariableArray` | the same, and "the plan is not of a closed world, and another build may use what no command here emits" | published with clang 19, GCC 13 and 14, 7 before and after; the twin of `wp584_a_changed_answer_that_verify_cannot_decide_is_not_published` moves nothing |
| `wp584_limit_a_lambda_in_an_edited_file_withholds_the_run` | `unsupported local/closure-owner` | the same, and "the plan is not of a closed world, and another build may use what no command here emits" | assertion and enumeration: published with all three, 7 before and after; the wrong twins move nothing with GCC 13 and 14. Explicit instantiation: as in the first row |
| `wp584_limit_a_right_image_with_a_pseudo_destructor_is_not_published` (`lost-read`) | `unaccounted spelling/pseudo-destructor-qualifier` | the same, and "the plan is not of a closed world, and another build may use what no command here emits" | published with all three, 7 before and after; the wrong twin moves nothing with GCC 13 and 14 |
| `wp584_limit_a_substitution_in_the_standard_library_is_undecided` | `unaccounted substitution/unaccounted` | the same, and "the plan is not of a closed world, and another build may use what no command here emits" | published with clang 19 and GCC 14, 3 movers, 7 before and after. The wrong twin asks `std::is_invocable_v`: with GCC 14 nothing is published, and the comparison is what refuses it. No GCC 13 row: where GCC 14 is installed too, the front end reads its library, and the comparison ends with "library mismatch" |

**End changes, a gain.** `wp623_the_same_header_in_an_edited_reader_is_judged` (C++17, 20, 23) runs with `--closed-world`. Before: `b.cpp` was refused, `legacy::also()` stayed, 1 mover. Now the compiled comparison accepts `b.cpp`, 2 movers and nothing stays, 7 before and after with clang and GCC 14. The old ends are kept in a row without `--closed-world`. The wrong twin `wp623_a_reader_of_an_edited_header_is_judged` (7 to 50) stays refused, now also with a GCC 13 and a GCC 14 database.

## Limits

- **What nobody emits is not compared.** A later user of the header, in a build the database does not show, can get another overload. So the acceptance needs the closed world: today `--closed-world` declares it. `known_wrong_wp794_what_nobody_emits_is_not_compared`: the program keeps 7; the first later caller gets 50 with GCC.
- **A symbol that the front end does not name** refuses the reader, in right images too. In builds with GCC without optimisation this meets every reader that instantiates `std::unique_ptr` of a class that moves: the constructor of the `std::tuple` in it is emitted out of line. GCC 13 leaves out of its symbol the type of a template parameter that depends on another one, which clang writes. GCC 14 and 16 write a constraint into the symbol and add a second symbol without it by `.set`. How common that is in a real tree is not measured. With `-O2` the program is published. `known_loss_wp794_a_constructor_of_the_library_with_a_condition`.
- **A changed number and, with GCC, a changed literal** refuse the reader, in right images too (WP-713).
- **The database's compiler decides; a product built by another compiler than the database names is outside the closed world.** `wp584_limit_two_compilers_that_disagree_in_the_moving_namespace` has a program that GCC 14 and clang read differently, and its right twin (C++20 and 23, both modes, `--closed-world`). Database clang: both are published, with clang 7 before and after; GCC 14 builds the program to 50. Database GCC 14: the program is refused ("the operand 7 became 50"), the twin is published. GCC 13 rejects the source and the image. With `--compiler <clang>=<GCC>` the run ends with exit 3 and writes nothing, because it is another compiler, not because a source is rejected: it ends before anything is compiled. The wrong twins in `closed_world_limits.rs` are under the same limit: with a clang database they are published, 7 before and after with clang; GCC builds the image to 50, or rejects it for a failed `static_assert`.
  - Two compilers, and a trait of the standard library: `std::is_invocable_v` asks whether a generic lambda can be called, and the better function is in the destination only. Source 7 with clang 19, GCC 13 and GCC 14; image 7, 50 and 50. A clang database publishes it (`known_limit_wp794_a_library_trait_that_only_gcc_answers_otherwise_is_published`), a GCC 14 database does not.

- **A lookup whose set can lack a candidate** (`substitution/lookup-incomplete`) is never an equal row, for the same candidate can be missing in both images. Its reader is refused at once and no compiler is asked. The front end of today does not give this cause yet; `wp794_a_lookup_set_that_can_lack_a_candidate_is_no_equal_row` (unit test) has it on constructed rows. The cause also counts under rule R5 of the acceptance by outcome, where rule R3 refused such a row already.

## Which lands second

With #465: `every_build_is_seen` in `migrate_run/second.rs` keeps the plan's declaration. It does not become `World::holds()`, which is false as soon as one command is left out: a released command must not stop the comparison of the others.

## Figures

- Library slice, 157 units at C++17 with clang++ 19 (level 19), on c90ce0e97c; only tests changed since:
  - With `--site-ladders`: 0 of 3,090 units move, and 3,088 on main. Wrong 0. 146 readers were compared: 136 equal, 10 refused.
  - **No name, so held: 10 readers.** 8 for the static local `LUT` of `hexdigit`, 1 for that of `hexDigitValue`, 1 for the function of a `thread_local` variable. Verify had accepted all ten. So this is the price of WP-713, and what the line at the top waits for.
  - This change decides no reader here: `decided_by_compiler` is 0, and no compared reader was left undecided by verify. The slice shows neither its gain nor its loss.
  - With `--judged-control`: not run to its end with this change. #496 alone ends with 0 of 3,090 too, after 40 of 40 passes, with 7 readers held in the last image.
- Closure of the `Support` library at C++23, g++ 13 with its own library, compatibility level 22, a release build. Measured with a build that accepts equal undecided rows by an earlier form of this rule (the measuring build, the product code of 1bc7bf30d6); **the merged code itself was not run on it.** 388 readers were compared: 307 equal, 73 held for a symbol without a name, 8 for a text or a number. 374 of the 388 reach the comparison only through equal undecided rows. Moves lost: all of them. The run ended with 0 of 7,698 units moved, against 7,688 with an earlier judge, abandoned after 24 images ("a definition is not the one that was planned"). In the second image verify accepted all 398 readers and only the comparison refused; the 27 units that it named stayed, and in the image without them verify rejected 318 readers. A release build says nothing about the limit at `-O0`.
- Mutants, on the code after that merge: 24, of which 22 are killed, 19 by unit tests and 3 by the programs. Two are equivalent:
  - `--records-only` without its reason "the comparison of what is emitted is off": an undecided reader is among the unaccepted readers already, and there is no answer of a compiler that could be shown or counted.
  - The gate without its condition that the run compares: a run with ladders accepts an image only when no reader is unaccepted, and with `--records-only` every reader counts as asked, so the condition is always true there.

  One more by hand: if a released command stopped the acceptance, `wp794_a_released_command_leaves_the_comparison_its_say` would fail.

## Not run

- After the merge of WP-713's last change: 249 `migrate_run` tests ran, those of the modules that this change touches, of the comparison (`emitted_*`) and of the closed world. 248 passed; the one that did not is a row of this change whose expected message WP-713 had reworded, and it passes with the new words. The unit tests of `slip_cli` for the comparison, the run and the options pass as well. Before that merge, 942 of the then 1293 tests of the suite ran on heads of this branch and pass; the hosted check runs all.
- The wrong twins of `derived_rows` that rest only on a recorded part that differs: they belong to WP-785 and are not in this tree. Whichever of the two lands second runs them; they have to stay refused.

🤖 Generated with [Claude Code](https://claude.com/claude-code)
