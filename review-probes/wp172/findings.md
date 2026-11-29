The review is finished: no wrong-answer. One must-fix: the reader is missing a guard the spec requires. Writing `/Volumes/AgentWork/slip-helper/.build/review-172/findings.md` was refused, so the complete findings are below. The worktree is clean (`git status --short` is empty) and all probes are saved.

## wrong-answer

None.

- **Q1 (inert).** The lists are formed at `crates/slip_digest/src/walk.rs:976-978`, after every `Output` field has been computed. `run()`'s closure is the identity.
  - What forming writes (key memo, located cache, cutters) is never read afterwards.
  - `w.bytes` and `owned_state.query` are put back.
  - `tests/inert.rs` compares the whole `Output`, stripping only `owned_lists` and `owned_unkeyed`. It is not a subset that could hide a difference.
  - The test has teeth: my mutation R2 forms the lists before the unit loop, and 105 of 4,044 dirs then differ.
- **All roots.** My probe ran 4,093 dirs over 9 roots (equal, differ, demand, indeterminate, resolved, rules, emitted, rule_use, own_lists). On every dir:
  - the lists are valid, round-trip and come out the same on two runs;
  - `Output` is identical with the lists on and off.
  - This covers keys first formed during list forming, namespace chains only the lists visit, and macro-declared entities.
  - `owned_unkeyed` was 0 on every dir, so that path is never exercised (S3).
- **Q2.** I temporarily added an assert, `assert!(!self.rules.is_empty() || self.owned_state.query)`, at the single place the class is read (`Walk::file_class` → `read_only.class`, `owned.rs:970`).
  - These all passed with it: the whole slip_digest suite (lib with 344 tests, every test file, every fixture kind including `rules/` and `ownership/`), and slip_cli's `owned_lists` and `ownership_observers` tests.
  - So `ReadOnly::files` and `EVERY_FILE` are interchangeable under the empty table for every kind, not only the roots P1 ran.

## must-fix

**M1. The reader accepts a space key that has a discriminator.**
- **Where:** `crates/slip_model/src/formats/owned_lists.rs:222-229`. Reader row 4 checks the kind and `name.validate()`, but not `disc`.
- **Spec:** `spec/model.md` §8.11 row 4 requires `disc == None`, and the `Space` grammar says "no discriminator".
- **Reproduction** (`probes/zz_probe_172.rs::zz_space_with_disc_is_accepted`):
  ```rust
  let k = Key { kind: KeyKind::Namespace, parent: Parent::Root,
                name: Name::Identifier(b"ns".to_vec()), disc: Some(Digest([7; 32])) };
  let l = OwnedList { scheme: SCHEME, file: b"/src/a.cpp".to_vec(),
                      spaces: vec![Space { space: k, opened: true, wide: vec![], local: vec![] }] };
  assert!(decode(&l.to_bytes()).is_err()); // fails: validate() is Ok and decode is Ok
  ```
- **Fix:** in the row-4 loop, add `if sp.space.disc.is_some() { return Some((ListLoc::SpaceKind(i), "space key has a discriminator")); }`, or give it its own `SpaceDisc(i)`. Add a row for it to `owned_list_reader_rows`.
- The writer is safe today, because `resolve_ns_key` filters on `disc.is_none()` (`owned_lists.rs:303`).

The predicate produced no wrong list (Q3 below).

## should-fix

**S1. A space can carry a name no namespace can have.**
- **Where:** `formats/owned_lists.rs:226`. `name.validate()` accepts any valid `Name`.
- **Reproduction** (`zz_probe_172.rs::zz_space_with_operator_name`): a namespace space named `Name::Constructor` decodes.
- **Fix:** allow only an identifier or the anonymous name, in both the spec row and the reader.

**S2. The reader's messages differ from the spec table in §8.11, which is normative.**

| Code (`formats/owned_lists.rs`) | Spec text |
|---|---|
| "file is empty" (:211) | "an owned list with an empty file" |
| "not a canonical absolute path" (:215) | "owned list file is not a canonical absolute path" |
| "an empty owned list" (:219) | "an owned list with no spaces" |
| "owned list ids are not strictly ascending" (:78) | "owned_lists blob ids are not strictly ascending" |

- The row numbering also differs: the code splits spec row 4 into two rows.
- **Fix:** use the spec's texts and assert them in the reader-row test.

**S3. Three of my mutations survive because of test gaps.**
- **R5: dropping `chain.reverse()` survives.** No shipped fixture declares a local entity twice in one file.
  - My fixture `zz_p08_static_same_file` kills it. With the mutation, `sf()` moves from 2:13 to 4:13 and `af()` from 5:18 to 5:29.
  - Source: `namespace ns { static void sf(); static void sf(); static void sf() {} namespace { void af(); void af() {} } }`.
- **R6: `located(e)` in place of `located(representative(e))` survives.**
  - My fixture `zz_p10_friends_externs` kills it. In `main.cpp`, a class template declares `friend void pf2(int);`, and `b.h`, included later, declares `void pf2(int);`.
  - The correct entry is in `b.h` at 2:6. The mutant puts it in `main.cpp` at 5:17 and leaves an empty space in `b.h`.
- **R7: dropping `unkeyed += 1` survives.** No test reaches the walk side of `map.owned.unkeyed`; `worker.rs:837` only checks that the counter is passed through.
- **Fix:**
  - Add the two fixtures. Their inputs and expected outputs are in `/Volumes/AgentWork/slip-helper/.build/review-172/probes/owned_lists_fixtures/`.
  - Add a unit test that puts an owned namespace member with `KeyRes::None` into `w.keys` and asserts `owned_unkeyed == 1`.

**S4. The CLI inertness test compares only a named subset of the shard.**
- **Where:** `crates/slip_cli/tests/owned_lists.rs:243`. It compares sections `[3, 22, 27, 28, 31]` plus the counters that are not `map.owned.*`.
- Other sections could change under `--owned` without the test noticing: causes, namespace parts, openings and surplus, made and fixed, and the outcome.
- **Fix:**
  - Require every section other than 43 and the counters section to be byte-equal.
  - Require that `--owned` adds no section other than 43.
  - Keep the stripped counter comparison, and compare the outcome too.

**S5. Inertness depends on the call staying last, and only a comment says so.**
- **Where:** `walk.rs:976`.
- R2 shows that forming the lists leaves state the walk reads later. P1 catches that today, but it can be made structural:
  ```rust
  let mut output = Output { /* ... */ owned_lists: Vec::new(), owned_unkeyed: 0 };
  if options.owned_lists {
      (output.owned_lists, output.owned_unkeyed) = crate::owned_lists::lists(&mut w);
  }
  ```

## note

- **N1.** H7 is the handback's M12 ("lists formed before `Output` is complete"). Moved to just before `names` (`walk.rs:939`), it survives every test, including `inert` and my all-roots probe. At that position it is equivalent, since nothing from `names` onward reads what forming writes.
  - The handback says M12 was killed by `wp172_owned_lists_fixtures`, so it must have been placed somewhere else; the mutation table should say where.
  - The placement that is killed is my R2, and only `inert.rs` catches it.
- **N2.** R4 is equivalent. The `KeyKind::Namespace` skip at `owned_lists.rs:136` is redundant with the `DeclKind::Namespace` skip at :131.
- **N3.** Block-scope externs are listed under the right space, but their display name lacks the qualifier: `block_ext(int)` under `space ns`. This is display only; the key is correct.
- **N4.** Under `--owned`, `map_unit_owned` (`map.rs:76`) asks `subject_path` about every buffer in the source manager (`owned.rs:158-163`).
  - A buffer that is neither an input nor named `<…>` fails the job with "a declaration lies in X, which is not an input" (`map.rs:122-140`), even when no declaration lies there.
  - This pattern already exists in `declare.rs:1067/1242`, `verify_job.rs:305/442` and `locate.rs:136`. I did not reproduce it.
  - Fix: classify with a path function that does not record the error.
- **N5.** The P3 probe is lax for local entries: it accepts "the key anywhere" and compares record keys, not `U(e)`.
- **N6.** The `published` cache trusts blob ids, so a deleted blob is not republished (`slip_cli/tests/owned_lists.rs:476-480`). This follows the spec's caching rule, but a store whose blobs are pruned under a live worker would point at a missing blob.
- **N7.** `Ownership::to_bytes` checks validity only with a `debug_assert`. The reader does validate.

## Results by question

- **Q3, the predicate.** One shared function handles each part:
  - the exclusions: `key_namespace` (`keys.rs:729`), shared with WP-144's `existing_res`;
  - the program-wide/local split: `is_program_wide` (`owned.rs:388`);
  - `file(d)`: `decl_file` (`owned.rs:376`), also used by `records::collect` and `existing_res`.

  There is no second copy. Every probe matched the predicate:
  - **Declarations in several files:** a declaration in `a.h` with the definition in `a.cpp` gives a wide entry at the first declaration. A static in two files gives a local entry in each file.
  - **Macros:** a read-only macro body that spells the name excludes the entity; a name passed as an argument or pasted with `##` is included. A namespace opened by a read-only macro gives a space that is not `opened`.
  - **Linkage:** `extern "C"` members are excluded. `extern "C++"` inside `extern "C"` is included, and so is a struct inside `extern "C"`.
  - **Friends:** a function first declared as a friend, and a hidden friend, are wide, with the entry at the friend declaration. A pattern friend is placed by `representative`.
  - **Namespaces:** inline-namespace members go under the inline space, nested unnamed spaces are written, and a namespace alias is local.
  - **Using:** a using-declaration gives local entries; a using-enum gives local `using_enum` plus shadow entries.
  - **Templates:** an explicit deduction guide is wide and implicit ones are not keyed. Explicit instantiation declarations and definitions are excluded. A variable template partial specialisation is excluded and its primary is included.
  - **Read-only includer:** an owned header entered from a read-only includer gets its list.
- **Q4, spaces.** Lists are closed under parents, `opened` means exactly "an owned opening is in this file", and an empty namespace is written. `int a::b::x` gets its entry in `a.h`, where its first declaration is. A file with only a qualified definition gets spaces that are not `opened`.
- **Q5, record and section 43.**
  - The section rules are right: map phase, ok status, ascending ids.
  - The section is present exactly when the job carried `files` and the shard is ok, with empty `lists` rather than absent.
  - Blobs are content-addressed, written once with an atomic rename, and deterministic. Two different contents give two blobs.
  - The only missing guard is M1.
- **Q6, the job and `--owned`.**
  - The refusals are right: `MapTask` refuses files plus a transform, `VerifyTask` refuses files, and the pool's `refused_extra` refuses both.
  - `slip parse --owned` reads its options through the same `ownership()` function as `declare.rs:1216`.
  - Without `--owned`, the code path is unchanged, the bytes are repeatable and there is no section 43.

## Mutations

Each mutation was applied alone and reverted with `git checkout -- <file>`.

| # | Mutation | File | Result |
|---|---|---|---|
| H1 (M1) | drop the `!w.owned(e)` check | owned_lists.rs | killed: wp172_owned_lists_fixtures |
| H2 (M5) | negate `is_program_wide` | owned_lists.rs | killed: wp172 fixtures |
| H3 (M9) | `opened` always true | owned_lists.rs | killed: wp172 fixtures |
| H4 (M11) | parents not closed | owned_lists.rs | killed: wp172 fixtures |
| H5 (M13) | `w.bytes` not restored | owned_lists.rs | killed: restores_walk_bytes |
| H6 (M8) | `decl_file` uses the spelling location | owned.rs | killed: wp172 fixtures |
| H7 (M12) | lists formed before `names` | walk.rs | **survived**, equivalent (N1) |
| R1 | `query` not restored | owned_lists.rs | killed: restores_walk_bytes |
| R2 | lists formed before the unit loop | walk.rs | killed: inert::a_rule_that_matches_nothing_changes_nothing (105/4044) |
| R4 | drop the `KeyKind::Namespace` skip | owned_lists.rs | **survived**, equivalent (N2) |
| R5 | drop `chain.reverse()` | owned_lists.rs | **survived** (S3); my zz_p08 kills it |
| R6 | `located(e)` | owned_lists.rs | **survived** (S3); my zz_p10 kills it |
| R7 | drop `unkeyed += 1` | owned_lists.rs | **survived** (S3) |
| R8 | drop `in_owned_file` in openings | owned_lists.rs | killed: wp172 fixtures |
| R9 | dangling parent accepted | formats/owned_lists.rs | killed: owned_list_reader_rows |
| R10 | section 43 status rule dropped | formats/owned_lists.rs | killed: section_43_invariants |
| R11 | `is_canonical` dropped | formats/owned_lists.rs | killed: owned_list_reader_rows |
| R13 | duplicate list ids accepted | formats/owned_lists.rs | killed: section_43_invariants |
| R12 | section 43 written only when lists are non-empty | slip_cli/src/worker.rs | killed: wp172_parse_owned_inert_and_section_43 |

No run exited with status 137 or was killed by capped-run.

## Kiln findings

None.

## Probes

All are in `/Volumes/AgentWork/slip-helper/.build/review-172/probes/`; the originals in the worktree were deleted by explicit path.
- `zz_all_lists.rs`: the all-roots probe.
- `zz_probe_172.rs`: the reader probes for M1 and S1.
- `owned_lists_fixtures/zz_p02` to `zz_p11`: the predicate probes, with expected outputs for `zz_p08` and `zz_p10`.