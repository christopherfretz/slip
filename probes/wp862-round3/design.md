# WP-862 round 3: design
Read at `48ed2117903fca249ce0d722376cc5d11750d41b` (`work/wp-862-proposals`). Paths are under
`crates/slip_cli/`. Nothing was built or run: every statement about behaviour is from reading.

## 0. A third wrong program (believed real by reading, not run; hand-built)
F5's program with all commands kept (so also after the F5 fix), and `a.S` making the symbol by a macro:

    .macro w p
    .weak _ZZN6legacy1cEvE1\p
    .endm
    w n

`-S` on a `.S` file gives the preprocessed text, not the text with its macros expanded. `Symbols::of`
(`src/emitted/identity.rs`) takes words that hold `_Z`: it sees `_ZZN6legacy1cEvE1`, never
`_ZZN6legacy1cEvE1n`. So `note_rest` says `a.S` does not hold the old symbol, the pair is accepted, and
the object of `a.S` still has it: source 8, image 104, as in F5. The same holds for `.irp`, `.irpc`,
`.altmacro`, and for `.include` (the symbol stands in a file the text does not show). The cure is in
item 3: such a text is no text. It is the only one I believe real; the others are in section 4.

## 1. Complete by construction
**Who narrows the set today.**
- `src/migrate_run/outside.rs` `of_plan(plan, run)` drops every excluded entry whose main file `--only`
  does not match (`left`): F5. It publishes only when `--only` matches every observer, because a run
  that leaves an observer out publishes nothing (`wp713_the_readers_that_only_leaves_out_are_named`).
- `src/migrate_run.rs` near line 401 gives the judge only the selected observers (`--only`, `--limit`).
  `second.rs` `Second::compare` hands it `basis.selected` without the readers that verify refused; on a
  retry (`sweep/control/compare.rs` `evaluate(image, Some(reader))`) that is one reader.
- `src/emitted/judge.rs` `note_rest(readers, ..)`: "the other commands" are those of `readers` that
  were not compared, plus `self.outside`: whatever the caller handed in.
- `rest.rs` `Sources` narrows nothing. `--owned`, `--readonly`, `--rebuilt` reach `Second::near` only.

**Decision: one owner, made from the plan alone.** In `src/emitted/rest.rs`, fields private:

    pub struct Commands { observers: Vec<Observer>, outside: Vec<Outside>, entries: u64, changed: Vec<String> }

- Its one constructor outside tests is `outside::of_plan(plan: &Plan) -> Result<Commands>`. It takes no
  `RunArgs`, so `--only` cannot reach it. `left` and the third argument of `not_selected` go.
- It holds every observer of the plan (k origins = k entries) and every excluded row of every
  configuration (one entry each), so also the entries of a database another configuration holds. Two
  entries of one file with different flags are two observers, each with its own text; entries with the
  same words are one observer with two origins: one text, counted twice.
- `of_plan` reads every database of the plan (today only those with excluded rows). File still the
  plan's (`content_digest` equal): its number of entries must equal origins + excluded rows of that
  configuration, else the run stops with `migrate run: the plan does not hold every entry of
  <database>: <n> of <m>` (stop reason `commands_do_not_add_up`). File changed or unreadable: its
  excluded rows have no command (as today) and get kind `database_changed`, reason "the database
  changed since the plan: plan again"; the summary lists it in `databases_changed`; the count is the
  plan's. No stop: a run without a pair by order loses nothing. Observers keep the plan's command.
- `Judge::with` takes `&Commands`. `note_rest` walks `self.commands`, never `readers`, and puts each
  entry in one part: `compared` (in `seen.compared`); `noted_from_one_text` (handed in, not compared,
  its source has a text); `no_object` (2a); `without_text` by kind (section 2); `not_judged` (an
  observer the caller did not hand in: verify refused it in this question, or `--only` / `--limit`
  leaves it out). The symbols of a `not_judged` reader are NOT used: taking its source for both would
  refuse the pairs of every reader of the same header in each image where verify refuses one reader,
  which is the normal state of the loop.
- The check, at the end of `note_rest`: the five parts, in entries, add up to `commands.entries`. If
  not, `Judge::compare` returns `Err("the commands of the database do not add up: ..")` and the run
  stops with `commands_do_not_add_up`.
- `not_judged > 0` never publishes, as a rule of its own: `Images::add` takes the cover, and
  `Images::compared(id)` also needs `not_judged == 0` of it (if the image had a pair by order).
- Summary, for the image the run ends with: `emitted_readers.paired_by_order.commands = { entries,
  compared, noted_from_one_text, no_object, without_text: {<kind>: n}, not_judged, adds_up }`, or
  `null` if no pair by order was asked about.
- `--only` after this chooses the readers that are compared. A command the front end does not take is
  always asked (by `Rows::ask` too, so it can now hold an image under `--only`). A reader left out is
  `not_judged`, and such a run publishes nothing, as today.

## 2. A command without a text
No kind can soundly become "refuse only the pairs whose names ..": an object nobody saw can hold any
symbol, whatever its language (C and Fortran can name `_Z..` by an assembler label). The one exception
is a command that writes no object.
- (a) Precompiled header, module interface only, syntax only: `no_object`, holds nothing, refuses
  nothing. No object of the link comes from it; what it declares reaches objects only through commands
  that have their own text. Known by its words: the last `-x` / `--language` before the input ends in
  `-header`; or no `-x` and the input ends in `.h .hh .H .hp .hxx .hpp .HPP .h++ .tcc`; or one of
  `-fsyntax-only`, `--precompile`, `-fmodule-only`, `-emit-pch`. `fn writes_no_object` beside `Line` in
  `src/emitted/tree.rs`.
- (b) `.s`, not preprocessed (input ends in `.s`, or the last `-x` is `assembler`): the file is its own
  text. Read it as written with `Symbols::of`, no compile. Without a text if a line begins with
  `.include` (kind `reads_another_file`) or `.macro`, `.irp`, `.irpc`, `.altmacro` (kind `makes_names`).
  A symbol in a comment counts as held: that only refuses more.
- (c) `.S`: `-S` gives the preprocessed text (today). The same check of the five directives; apply it
  to every text noted from one side (a compiler does not write them).
- (d) C, Fortran, any language whose driver is `gcc`, `g++`, `gfortran`, `clang`, `clang++`
  (`said_by_name`): `-S` with the command's own words, as today. No change.
- (e) Does not compile: `does_not_compile`. It may fail only here (a generated file not built), so the
  build may still have its object. (f) `compiler_not_known`. Also `compiler_not_on_machine`,
  `no_text_written` (none, or not UTF-8), `out_of_time_or_memory`, `not_listed` (a reader whose files
  the front end does not say). All of these refuse every pair.
- Counted: a new `Rule::NoText` (JSON `refused.without_text`) takes the refusals that `Rule::Elsewhere`
  gives today for `seen.silent`: the summary shows what these commands cost. `compiled_for_pairs`
  gets `kind` in `without_text[]`, and `read_as_written` for (b). The kind is an enum set where the
  reason is made (three places in `note_rest`, one function in `build.rs`), not read from its words.
- The user's way out: `--publish-unconfirmed=<main>` also takes a command without a text out of rule 2
  and lists it under `not_confirmed` with its kind. Last step of item 3; leave it out if the round is full.

## 3. The assembly reader's reach (F6)
**Today** (`src/emitted/asm.rs`): `second_name` reads only `.set <name>, <value>`. In `locals()` the
name is defined only if `is_symbol(value)` (one symbol, no sum, not `.`). In `Reader::line` the line
opens a block (`= <value>`) only if the name is a made label or the value is one symbol; any other
`.set` is a plain line of the block before it. `=`, `.equ`, `.equiv` are plain lines. `.symver` and
`.weakref` (`SHOWN`) only mark a symbol as shown. So `.set x, .L_MergedGlobals+8` defines nothing: `x`
is not local, becomes a guess by order, no entity has its name: `nothing compared defines the symbol`.

**Decision.** `.set name, label+offset` as a definition is sound: the assembler does define `name`
there, and the block `= <value>` is compared as written (the made label by the block it stands for,
the number as a number), so another place in the merged block is a difference, never an equality.
- One function reads all four forms: `.set N, V`, `.equ N, V`, `.equiv N, V`, `N = V`.
- `N` is defined by the line, in `locals()` and as a block in `Reader::line`, if `V` is one symbol
  (today), a place (`.` with or without a number; block in the current section, as today for made
  names), or one made label with or without `+n` / `-n`.
- Any other `V` (two symbols, a difference of labels, a symbol that is no made label plus a number) is
  a form not read: for a made name nothing changes; for a name with `_Z` the line stays a plain line
  (compared as text, which is sound) and defines nothing. `.weakref` and `.symver` define nothing.
- Visible, not silent: when a pair ends as `Rule::Undefined`, find in the texts of its readers the
  first line where the symbol stands whose first word is a directive not in `SHOWN` or `ATTRIBUTES`.
  The reason becomes `nothing compared defines the symbol; <directive> names it, a form that is not
  read`; the summary gets `paired_by_order.undefined_named_by = { "<directive>": n }` and `first`
  (`<main>: <directive>`). No list of known directives, no new refusal: a reason and a count.

## 4. Other places a pair by order could pass on less
1. `second.rs` `Images::add` EXTENDS `asked` and `answers` over several whole questions about one image
   id, and the retry path takes stored answers. Two questions that each lacked a reader can add up to
   "all readers asked", with answers each confirmed without the other reader. A hole in principle; I
   could not show a run that reaches it (verify must change its mind twice about one image). Close it:
   each whole question REPLACES `asked`, `answers` and the cover. Test:
   `wp862_one_question_has_to_have_every_reader`.
2. `second.rs` `Second::compare`, the path for fewer readers: a reader the whole question never had has
   no stored answer and is accepted alone; only `Images::compared` at the end stops the run. Refuse it
   there (`the question about all readers did not have this reader`). Test:
   `wp862_a_reader_the_whole_question_did_not_have_is_refused_alone`.
3. No holes: readers that verify refused (the image cannot publish; now the part `not_judged` with its
   own gate); `Sources`; the disk cache of `Builder::side` (keyed by compiler, words, environment and
   the digest of every file read); a released reader or command (the user's printed word).
4. Bank passes: `Second::compare` returns at once. No hole by its comment (a banked image is not
   published; `passes::gate` judges the flat image). I did not follow every path that publishes.
5. `tree.rs` `left_out` drops every `-W` word, so `-Wa,--defsym,<symbol>=..` names a symbol no text
   shows. Hand-built only: earmarked, one sentence in the spec (a limit), no code.
6. Outside this unit: a pair by ROW is still not asked of the commands no edit
   reaches (WP-713 limit, WP-623). F5's program with a symbol that has a row would still publish.

## 5. The round-3 package
**Item 1: the commands add up (F5).** Worth a submit alone.
- `src/emitted/rest.rs`: `Commands`, `Cover` (five parts, `adds_up()`), `Kind`. `outside.rs`: `of_plan`
  as in section 1, `not_selected(plan, selected)`. `migrate_run.rs`: the judge and `Rows::ask` get
  `Commands`. `src/emitted/judge.rs`: `note_rest` walks it, returns the cover, checks the sum.
  `second.rs`: `Images::add` replaces and stores the cover; `compared`; the refusal of 4.2; the JSON.
- `wp862_a_command_that_only_does_not_match_is_asked_for_its_symbols` (`tests/migrate_run/`): F5's
  program with `--only m.cpp`, both modes: the pair is refused ("another command keeps it"), nothing of
  it is published, `commands.entries` is 2, `adds_up` is true.
- `wp862_the_commands_of_a_pair_add_up` (`tests/emitted_module/unreached.rs`): observers with one and
  two origins, one not handed in, two outside (one without a command): each part has its number of
  entries; a `Commands` whose `entries` is one more gives the error.
- `wp862_a_plan_that_does_not_hold_every_entry_stops_the_run` (unit, `outside.rs`);
  `wp862_a_database_that_changed_is_counted_and_named` (kind `database_changed`, pair refused, file
  named); the two tests of 4.1 and 4.2 (unit, `second.rs`).
- Ends that change: `wp713_the_parts_of_the_readers_add_up` (the second `add` replaces the first: assert
  the counts of the second question alone, still adding up to 5);
  `wp713_the_readers_that_only_leaves_out_are_named` (`third.S` is no longer left out: one reader
  named, the line says 1); helpers in `tests/emitted_module/` build a `Commands` (test constructor).
- If the sum check fires on existing fixtures, `slip_cdb/src/plan.rs` drops an entry somewhere: give it
  an excluded row. Do not loosen the check.

**Item 2: names given a value (F6).** `src/emitted/asm.rs`, plus the reason and the count.
- `wp862_a_name_set_into_a_merged_block_is_defined`: `.set <old>, .L_MergedGlobals+8` against the same
  with the new name is equal; `+8` against `+4` is a difference.
- `wp862_the_forms_that_give_a_name_a_value_read_alike`: `.set`, `.equ`, `.equiv`, `=`.
- `wp862_a_name_in_a_form_not_read_is_named`: `.symver`, and `.set x, a-b`: `Rule::Undefined`, the
  reason names the directive, `undefined_named_by` counts it.
- `wp862_merged_globals_of_clang_are_compared`: clang `-O3` on aarch64, where there is one.

**Item 3: commands without a text, by kind (F7, section 0).** `tree.rs`, `build.rs`, `judge.rs`,
`order.rs` (`Rule::NoText`), `second.rs` (JSON).
- `wp862_an_assembler_file_that_is_not_preprocessed_is_read_as_written` replaces
  `wp862_loss_an_assembler_file_that_is_not_preprocessed_holds_the_pairs`: the answer is now equal,
  nothing is compiled for `b.s`, `read_as_written` is 1.
- `wp862_an_assembler_file_as_written_holds_the_symbol_it_names`: `b.s` with `.weak <old>`: refused.
- `wp862_an_assembler_file_that_makes_names_is_no_text`: the program of section 0 as `.S` and as `.s`,
  and one with `.include`: refused, kinds counted.
- `wp862_a_command_that_writes_no_object_holds_nothing` (`-x c++-header`, `-fsyntax-only`);
  `wp862_a_command_without_a_text_holds_every_pair_by_order` changes its end: `NoText`, a kind each.

**Spec** (`spec/landed/migrate/WP-862.md`).
- Rule 2: "No command of the database keeps the old symbol or already has the new one. The commands are
  all entries of all databases of the plan; `--only` and `--limit` choose the readers that are
  compared, not the commands that are asked. Each entry is compared (source and image), or noted from
  the one text of its source, or writes no object, or is without a text, or is a reader that was not
  judged. The five counts add up to the number of entries, or the run stops. A reader that was not
  judged lets nothing be published. One command without a text refuses every pair by order."
- Rule 3: the rule of section 3 replaces "a second name that is a sum or a place is defined by no text".
- Known limits: "Code outside the database is not seen." Delete "and neither is a command that the
  run was told to leave out". One new sentence, honestly a limit: a symbol that only `--defsym` on a
  command line names is not read.
- What this costs: one compile per command that no image reaches, once per run; a `.s` file is read,
  not compiled; the kinds of section 2, what each refuses, and the counts that show it.
