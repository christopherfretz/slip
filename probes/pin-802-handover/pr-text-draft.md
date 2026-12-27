# WP-802: trial of a new front-end pin, not for review

**This is a trial of a pin. It is open only for hosted runs of all tests, not for review and not to be merged.**

- The pin is a trial merge: Kiln's main `a939225fa3` with the first state of Kiln WP-6524 (`c38aac630a`), on the Kiln branch
  `trial/pin-a939225f-c38aac63`. That branch goes away, and nothing may depend on it.
- The later state of WP-6524 refuses more again, as the pin on main does (a using-directive, a later overload, a `using enum`). So the
  list of turned tests is an **upper bound** of what turns at the real pin. The rows from WP-6524 are marked.
- WP-801 (a kept call of the destination) is merged in.

## Red on purpose

The 24 tests of this table, `render_wp221_…` below it and the five of the next table are not turned. A check that is red for one of them alone reads as expected.

| Tests | Binary | Reason |
|---|---|---|
| `attempts::failed_adl_lookup_carries_the_associated_namespace` | `slip_digest`, `subst_partial_match` | waits for Kiln WP-6640: the argument in front of the failure counts in a variable template |
| `failed_attempts::complete_failed_alias_default_and_nttp_type_are_compared` | `slip_digest`, `subst_additional_kinds` | the same |
| `failed_lookup::*`, 15 of its 16 tests (all but `a_constant_that_asks_for_a_later_definition_has_two_values`) | `slip_cli`, `verify` | waits for Kiln WP-6640: a member behind a failed qualifier counts |
| `wp318_verify_compares_complete_failed_matches`, `wp291_member_pointer::wp291_wp4282_variable_partial_member_pointer_is_refused` | `slip_cli`, `verify` | waits for Kiln WP-6640 |
| `wp493::wp493_e_bitmask_in_inline_member_default`, `wp493::wp493_e_bitmask_in_inline_member_local` | `slip_cli`, `verify_job` | waits for Kiln WP-6640 |
| `wp391_nested_attempts_left`, `wp391_nested_outer_callee_changed` | `slip_cli`, `verify_wrong_images` | a question to the front end (WP-5745): the certificate of a `void_t<Op<Args...>>` specialization is lost. Refused before and after |
| `wp386_k2_optional_eq_verified_since_kiln_wp5139` | `slip_cli`, `verify_wrong_images` | a question to the front end (WP-5745): **a right image, accepted on main, is refused** (libstdc++ 14, C++17, level 19) |

A new question to the front end, red until it is answered: `render_wp221_libcxx_class_traits_has_xxx` (`slip_cli`, `relocate_render_verify`). A partial
specialization that a macro writes loses its certificate (WP-5745). Verified on main, accepted by outcome here.

### Right programs the new pin loses

The value is the same before and after in the image that main publishes, with g++ 13, g++ 14 and clang++ 19. At the submit of the real pin,
each one that is not answered by then becomes a `known_loss_…` test that asserts the loss exactly.

| Test (`migrate_run`) | Lost by | Rejected by | Kiln |
|---|---|---|---|
| `failed_lookup::wp802_an_unrelated_function_in_the_destination_is_published` (two programs) | engine, ladders | one changed row of a template of a read-only header. Only where that header already opens the destination | WP-5745, by build |
| `wp630_kept_root::wp630_a_trait_whose_failed_attempt_vanishes_moves` | engine, ladders | an undecided row | WP-5745 |
| `wp630_known_base::wp630_known_loss_a_harmless_dependent_base_keeps_the_file`, form `ordinary` | engine; the ladders publish it with the call kept | the image does not compile | WP-5792, by changelog |
| `wp630_known_base::wp802_a_specialization_whose_base_hides_nothing_moves` | engine | the image does not compile | WP-5792, by changelog |
| `wp630_known_base::wp802_an_alias_that_no_specialization_rebinds_moves` | engine, ordinary | the image does not compile (engine) | WP-5792, by changelog |

The end is the same with and without `--judge-rounds` (20 for the ladders, 40 for the engine).

## The change

Slip builds against the new front end, and the digest writes what the front end records more: the scheme goes from 15 to **21**.

| Field | Kiln | Digested |
|---|---|---|
| what the element count of an expansion statement was computed from | WP-5619 | yes |
| the operators that the loops over a range argument of a metafunction selected | WP-5619 | yes, a new resolved property |
| whether a functional cast `T{y}` keeps `y` itself | WP-6087 | yes |
| the alignment that an `alignof` keeps | WP-5906 | yes |
| a variable without a declaration ("retired") | WP-5619 | no: a reference to one already reads differently |
| six new fields of the front end's arguments | | no: input and output of the driver |

Each digested field has a pair of programs that only it tells apart. `docs/wp/WP-802.md` has the pairs, and the steps that find the
fields for which the compiler gives no error.

## Turned tests

A test keeps what it was for. Where its purpose was not the count, its fixture still shows the purpose, and one new test pins what
the old fixture gives now. Every turned test names its cause.

**A gain**

| Change | Kiln | Tests |
|---|---|---|
| two right images with an expansion statement are accepted; both were a known loss. A range that a reflection function iterates has one cause less | WP-5619 | `verify_wrong_images::wp611` (2) |
| the element count is recorded | WP-5619 | `differ`, `determinism` |
| the constraint of an implicit guide has an account | WP-5685 | `guide_constraint_rows` in `slip_digest` (2) and in `migrate_run` (5): `migrate run` publishes nine right programs that the engine and the ladders held before, with the same values under g++ 13 and clang++ 19 |
| the `->` of a failed attempt has its row | WP-5603, by reading | `template_head_spec_rows::wp350_*` (2), `migrate_run::wp474_gate` (7): their programs have another attempt now, whose row is really missing; every assertion stays. The old reader is published, with the same value before and after |
| a destructor name behind a dependent object has its rows per instantiation | WP-5792 | `rules`, with a new wrong twin |
| a member that nothing instantiates is not in the start-up list; one that a default template argument names is | WP-5674 | `start_up` (2) |
| a GCC that a command names selects its own headers, and the warning goes | WP-5681, by reading | `census` (1) |

**Wrong images that are not published any more**

| Change | Kiln | Tests (`migrate_run`) |
|---|---|---|
| a column inside a macro is that of the expansion's end, as in clang++: 12 programs whose value changed with the edit | WP-5556, by build | `wp603_proposals::wp603_a_position_at_the_expansions_end_…` (3) |
| what each specialization finds is recorded: two programs, 50 became 4 and 2 became 1 with clang++ | WP-5792, by changelog | `wp630_known_base::wp802_a_specialization_that_…_is_not_published` (2) |
| the same for a dependent base, and this one is published and right: main's image was wrong with clang (50 became 4) | WP-5792, by changelog | `wp630_known_base::wp802_a_dependent_base_that_hides_an_alias_before_a_member_keeps_its_value`. Its right twin is published too, except by `--site-ladders` without `--judge-rounds` |
| 9 of the 17 programs that g++ reads in another way than clang++. **The known limit stays and is smaller: 8 are still published and still wrong with g++** | WP-5745, by build for two of the 9 | `failed_lookup::known_wrong_gcc_looks_a_name_up_where_clang_does_not_and_it_is_published` |

**A macro that opens the namespace, beside code in the destination.** Kiln WP-6068 certifies this cut where the unit has the destination
populated, so `migrate run` moves such a file: `migrate_run::wp802_macro_root` has the right program and three wrong twins, which no mode publishes (7
as written, 5 when moved by hand; g++ 13, g++ 14, clang++ 19; C++20 and C++23). The tests that showed the front end's refusal change:

- `relocate_fold::wp802_a_macro_cut_is_certified_beside_a_populated_destination` was
  `wp426_macro_cut_refuses_when_kiln_rejects_the_split`. It asserts the cut now, and in a second row Slip's own refusal of an inline destination.
- `requal_chains::requal_chain_root_cut_carries_kilns_refusal` has an inline destination and is the only test left that shows the front end's
  refusal. Its chain has one more `inline_mismatch` line in front, because Slip refuses the block first. The reason of the root cut has no
  `macro_body:` in front any more: Slip writes that word only for the refusal it acts on. 33 other programs showed no refusal of the front
  end as the first cause, which is no proof that none exists.
- `wp276_reader_veto::using_only_reader_refusal_is_pinned_then_gate_rejected` has an inline namespace in the destination and the same reason as before.
- `wp276_reader_veto::wrapped_reader_refusal_contests_the_staying_declarator` is **removed**. About 20 variants show no "contested" row at the
  new pin; that is no proof that none exists. Contested sites stay covered by `wp476_passes` and `wp361_dir_residue`. The program is in
  `docs/wp/WP-802.md`.

**A known loss, by the front end's unit**

| Change | Kiln | Tests |
|---|---|---|
| an operand behind the one that failed counts | WP-5745 | `subst_partial_match::attempts` (9) |
| a disjunct behind a satisfied one, or a conjunct behind an unsatisfied one, counts | WP-5745 | `gpat`, `subst_additional_kinds`, `differ` (2), `equal` |
| a failure that is not on Kiln's list counts | WP-5745 | `units::tests` (2), `differ` |
| a constraint that is not on the closed list counts | WP-5645 | `gpat` (2), `differ`, `indeterminate` |
| `std::same_as` of two classes, and the constraint of `std::coroutine_traits`, count | WP-5645 | `relocate_render_verify::wp234_holds::adl_hold_r2_co_await`, refused before and after |
| one place of libstdc++'s `__3way_builtin_ptr_cmp` counts | WP-5745 | `relocate_render_verify::wp319_definition_time_using_shadow_stays_even_when_not_selected`, refused before and after |
| **from verified to accepted by outcome:** a call of a function by its qualified name in a concept counts | WP-5645, by reading | the `transform` case `rename/ref-lambda-and-requires`: the same edits, written, exit 0. The new twin `rename/unqualified-call-in-a-concept` stays verified |
| a lambda given as the argument of a concept counts | open | `verify_wrong_images::wp611` (1): the right image is still accepted |
| a variable that only a default argument names is not in the start-up list; g++ starts it | WP-5674 | `start_up` (1), a known limit |
| **WP-6524, may turn back:** a call that a using-directive answers is refused by the engine | WP-6524 | `migrate_run::kept_callee::wp802_known_limit_a_call_answered_by_a_using_directive_is_refused` |
| **WP-6524, may turn back:** the ladders do not keep a using-declaration back that a qualified call names | WP-6524 | `migrate_run::kept_callee::wp802_known_limit_a_using_declaration_that_a_qualified_call_names_is_not_kept_back` |

**Only a word or a count changes** (`migrate_run`, where nothing else is said), and nothing that is published:

- `header_included_twice::a_header_included_twice_or_shared_location_…`: the conjunct that fails stands last in the fixture, and every assertion stays. The
  old fixture is a new test: its row is undecided now, not changed (WP-5745, by build).
- `wp630_flipped_value::wp630_a_lost_attempt_that_defines_a_friend_is_not_published`: one changed row, not two. `flag(Tag<int>)` stays, the deduction of
  `seen<int>` is undecided (WP-5745, by build).
- `wp630_type_first::wp630_a_dependent_alias_of_a_class_is_not_respelled`: two of its seven messages, `use 'template' keyword to treat …` for `use of
  undeclared identifier 'legacy'`. clang++ 19 gives both. The front end's unit is not known.
- `slip_model::owned_list_round_trip_and_goldens`: the scheme number in the golden files.
- `pitfalls` (`slip_cli`), row `n55-unresolved-name-against-a-resolved-one/good`: a right image, refused before and after. The row of the concept is undecided now, not
  changed, because a disjunct behind the satisfied one counts (WP-5745, by build). The wrong image beside it is still caught by its own row. This test is
  red in the hosted run of 4931d8fe39, beside the 30 names that are red on purpose, and turned in the commit after it.

**Only the reason changes.** `migrate_run::derived_rows::a_changed_row_rejects`: six programs are kept back before and after, and
another row is the first that rejects (WP-5745). The pinned bytes, golden files, format numbers and one pinned unit digest (`relocate_render_verify::render_wp232r_…`) move with the scheme and with the front end's formats.

**The runner of the `transform` step.** Its list of states lacked `verified_by_outcome`, which `spec/edits.md` §8.5 has and `rename` writes on main too. A case may
expect it now, and an unknown state still fails.

## Limits

**A lookup that is not whole stops the run.** The front end marks a set of functions that it did not search in every namespace. Slip refuses
such a set. The one written form known: a lambda in the requires-clause of a function template, with a class in its body that is an
argument of a call. One such file, and the run publishes nothing (`lookup_unknown`, `… not whole (not-searched)`). `slip migrate survey`
found no such set. It reads the sources as they are written, not a moved image:

| Set | Standard | Clang level | Library | Units | With a mark |
|---|---|---|---|---|---|
| `clang` to `llvm`, a populated destination | C++17 | 19 | libstdc++ 14 | 104 | 0 |
| LLVM's `lib/Support` slice | C++17 | 19 | libstdc++ 14 | 157 | 0 |
| closure of an LLVM subset | C++23 | 22 | libstdc++ 13 | 398 | 0 |

No program tried published a wrong image: 20 are kept as tests, and main publishes none of them either. WP-807 is to hold the file and
not the run.

**A friend that g++ makes where a variable is named.** A friend that only the initializer of a variable brings in, where the variable is no
constant and is a specialization of a variable template or a static data member of a class template. g++ instantiates it at the mention,
clang and Kiln at its use (WP-5674). An image that moves the mention behind a reader of the friend is accepted by outcome and changes the
value with g++ 13, 14 and 16.1, not with clang. Main refuses it. 35 programs pin it, 22 of them wrong with g++. In the program that was
tried, `migrate run` published the right order.

**An aggregate in a cast.** `Agg{Agg{1}}` and `Agg(Agg{1})` in the signature of a template: Kiln refuses the second template as a redefinition;
clang++ and g++ take both.

## The library of a database

On a host with libstdc++ 13 and 14, a database whose compiler is `g++-13` is read with libstdc++ 13 now, and was read with 14 before. This is
the same change as in the census row above. The library label of a figure at the new pin is read with the check in `docs/wp/WP-802.md`, never
taken from a run at the old pin. A database of 409 commands leaves out the same 4 entries before and after.

## Figures

LLVM's `lib/Support` slice, 157 units, C++17, level 19, once in the judged engine and once in the ladders, with the same end: 3088 of 3090 moved, nothing wrong,
nothing refused, and the patch is the same as before, byte for byte. Decided by the records / accepted by outcome / not changed by the edit: 17 / 129 / 11
before, 16 / 130 / 11 now. The one reader is `Support/DivisionByConstantInfo.cpp`: the constructors of `std::optional<long>` and
`std::optional<unsigned long>`, and of their base `std::_Optional_base`, have no certificate any more (WP-5745, by analogy). It was run at c78b0fee98; from there to
the head no file under `crates/*/src` changes, only tests, documents and the harness (`xtask`), and the front end's tree is the same.

An uncut closure of the library, 409 commands, 398 readers: C++23, g++ 13, libstdc++ 13, level 22, closed world. The figures are of the last judged image of
a run in which main publishes nothing (0 of 7698 moved, 374 readers rejected because their undecided rows have no other judge). So the closure
says nothing about moves at the pin; the slice does. Both judge the same image:

| 398 readers | main | this pin |
|---|---|---|
| decided by the records | 21 | 19 |
| accepted by outcome, with equal undecided rows | 3 | 5 |
| undecided, all rows equal | 374 | 374 |
| with a row that differs, or on one side only | 0 | 0 |

So the records alone decide two readers less at C++23. Both are accepted by outcome: `BinaryFormat/Minidump.cpp` (34 rows around `__int128`) and
`Support/DivisionByConstantInfo.cpp` (2 rows, constructors of `std::optional`). None is held. The undecided rows of all readers grow from 410,232 to 654,160,
every new one equal on both sides.

The growth (244,296 new rows, 368 gone) is by kind 50% satisfactions of a constraint, 19% matches of a partial specialization, 17% deductions, 10% aliases and
3% others; at least 92% are of templates of libstdc++, and the first five make 31%: `std::__detail::__iter_traits_impl` (8.5%), `std::get` (7.3%),
`std::__iterator_traits` (5.7%), `std::__detail::__iter_concept_impl` (5.5%), `std::__detail::__iter_traits` (4.3%). The tables of this count hold no cause
per row, so it is not known which change of the front end brings which share; by reading only, the constraints fit WP-5645, the matches and deductions WP-5745.

Main's 21 are not #496's 14: that figure counts compared readers only, on another image, and 9 of the 21 are C files, which are not compared.

Not measured: what the additional rows cost in time and in space.

🤖 Generated with [Claude Code](https://claude.com/claude-code)
