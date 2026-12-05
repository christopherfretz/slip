# Design 257r: the gate's toolchain preflight (Fable revisit, trigger (b))

Unit: WP-257, head `205030e8a`, PR #93. This design replaces the preflight model of fix rounds 1 and 2. The coordinator turns it into fix round 3 without re-deciding it.

Probes: `docs/design/notes/257r-probes/oracle-probes.sh` and its output `oracle-probes.out` (P1 to P7, cited below).

## 0. Incident during this design (read first)

At 11:49 ET on 2026-12-03 a first version of my probe script wrote through a symbolic link and replaced `/usr/lib/llvm-19/bin/clang` (the container's clang 19 driver) with a 54-byte shell script that re-ran itself. From 11:49 to 11:52 any `clang-19` or `clang++-19` run in this container looped or failed.

- Repair, 11:52: I downloaded the installed package version (`clang-19 1:19.1.7-3+b1`, `apt-get download` into my scratchpad), extracted that one file and put it back. Its MD5 equals the package manifest's (`d469f83b…`), `dpkg --verify clang-19` reports no changed file, and `clang++-19` compiles again. Nothing else was installed or changed. The file's modification time is now 2026-12-03 11:52.
- **For the coordinator:** a test, gate or review that ran clang in this container in those three minutes may have hung or failed for this reason. Re-run it before reading its result.
- The cause is a hazard for fix round 3 too, so it is in the contract (§6, item 9): a test that links to the host compiler must never open that path for writing.

## 1. Why the last three rounds failed

Rounds 1 and 2 treated the oracle as a black box and compared more and more of what it prints. Every finding since (V-1, SF-3, WA-1, MF-3, N-5) is the same thing: a channel into the clang process that the comparison did not happen to print.

A black box has unbounded channels. A wrapper can add `-D`, `-include`, `-ivfsoverlay`, `-fms-extensions` or `-resource-dir`, and most of those change no search list (P6: a `-DZZ=1` wrapper prints identical lists). Comparing lists, however complete, cannot close the class.

A clang process has exactly five inputs: the program file, its arguments, its environment, its default configuration files, and its working directory. The design fixes four of them by construction and identifies the fifth. Comparison is then left with one job it can do: check that Kiln's driver and clang's driver, given the same command, search the same directories in the same order.

## 2. Decisions

### D1. The oracle is run in one fixed shape, everywhere (the oracle's side moves)

`oracles::clang_command` is the only constructor of an oracle process, in the gate and outside it. It changes to:

- **Exact environment:** `env_clear()`, then `TMPDIR` only. No `PATH`, no `HOME`. Clang needs neither for `-fsyntax-only` (P1: the search list is identical; P4: a relative `CPATH`, `CPLUS_INCLUDE_PATH` and `CCC_OVERRIDE_OPTIONS` in the caller no longer change the verdict).
- **`--no-default-config` as the first argument.** No default configuration file is read (P3).
- The program is an absolute path (it already is, `resolve_clang_path`), and the rest is as today (`-fsyntax-only`, `-fno-crash-diagnostics`, the working directory, the optional `-MD`).

This answers question 4: the transform's spawn moves, so the oracle runs as Kiln does, which reads none of these variables and no configuration file. Preflight does **not** refuse on `CPATH` and the like being set. In the gate they are already outside the gate environment, and after D1 they cannot reach the oracle from any caller.

It also closes N-5 on the oracle's side by construction: nothing but the test's own command puts `-D`, `-std=` or `-f…` on the oracle's command line.

### D2. Preflight observes the oracle only through that same constructor

Every clang process preflight starts to learn about the oracle is built by `clang_command` with report flags added. Preflight has no `Command::new(clang)` of its own. This is V-1's class (queried one way, run another) closed structurally.

### D3. Identity: the gate's oracle must be the clang++ of the LLVM Kiln selected

Preflight fails unless the real path of `clang++-19` on the gate `PATH` equals the real path of the clang driver of Kiln's selected LLVM installation.

- Kiln's answer exists at the pin: `Toolchain::find_tool(Tool::Linker)`, which is `<llvm>/bin/clang++`. `slip toolchain --json` emits it as `clangxx` (`null` when Kiln found none, which fails preflight).
- On this host both sides resolve to `/usr/lib/llvm-19/bin/clang` (P5).
- A wrapper script, a `ccache` link, a copy or a hard link elsewhere has a different real path and is refused. A symbolic link to the real driver passes, and it is the real driver: clang takes its installation and resource directory from the executable's own real path.
- Preflight also fails when Kiln selected no LLVM. The gate needs libc++ 19 in any case.

With D1 and D2, a program that passes D3 receives only xtask's arguments and environment. So WA-1 (`-nobuiltininc`, `-resource-dir`), MF-3 (a wrapper exporting `CPATH`) and N-5 are closed by one rule, and so is every other flag a wrapper could add.

The identity check does not short-circuit. Every other check still runs and reports, so each existing wrapper test keeps proving that its own comparison fires.

### D4. What is compared: one invariant, four probe commands

Scope: the header search of a C++ command. For each flag set `F` of this table, both sides are asked about the same command, `clang++ F -x c++ <empty file>`:

| | flags `F` |
|---|---|
| 1 | (none) |
| 2 | `-nobuiltininc` |
| 3 | `-stdlib=libc++` |
| 4 | `-stdlib=libc++ -nobuiltininc` |

- **Kiln's list `K(F)`** is the search list in Kiln's lookup log for that command, parsed by `slip_kiln` through the entry point every transform parse uses (§3).
- **The oracle's list `O(F)`** is the block clang prints between `#include <...> search starts here:` and `End of search list.` when `clang_command` runs that command with `-v` (§4).

Checks, each fail-closed:

1. **Quote lists are empty** on both sides, for every `F`.
2. **Builtin entries are told by each side's own switch.** On each side, `list(F, -nobuiltininc)` must be `list(F)` with some entries removed and nothing else changed. The removed entries are that side's *builtin* entries. If it is not a pure removal, preflight fails.
3. **One slot, same place.** In `list(F)` on each side the builtin entries must form exactly one contiguous, non-empty run. Replace the run by a marker. The two marked lists must then be equal, entry by entry, as real paths.

Nothing is stripped, sliced or sorted. Check 3 is the whole ordered `<...>` list, so it replaces round 1's default-library comparison, round 2's libc++ comparison and round 2's system-list comparison, and it covers `-idirafter`, `-isystem`, `-I` and reordering as before.

**Builtin headers differ by design.** Kiln ships its own (`<resource>/include`, with `<resource>/include-clang22` before it at compatibility level 22), written for Kiln's builtins. Clang uses its own. "Same toolchain" for builtins therefore means: both have builtin headers, and both search them at the same place in the order. Their contents are not compared. That is a written limit (§7, L2), not a check to add later.

Kiln's run can be two directories (the overlay, when its resource directory has one) against clang's one; that is why the slot is a run and not an entry.

Not verified by a run here (I built nothing): that the lookup log of an empty file holds the full list, and what Kiln's run is on this host. Both follow from Kiln's source at the pin (`kiln_pp/src/lookups.rs`, `toolchain.rs`); neon's first probe confirms them, and reports instead of adjusting if they do not hold.

Kept from earlier rounds, unchanged in meaning: LLVM major 19 on both sides; libc++ present with `<ranges>`; Kiln's GCC installation equals the oracle's `Selected GCC installation:`, failing when one side has none; absolute `PATH` entries; `slip toolchain --json` failures fail closed.

### D5. Predefined macros, language standard and `-f` flags are not compared (question 3)

- On the oracle's side they cannot be injected after D1 to D3.
- On Kiln's side nothing on the host can inject them: Kiln reads no configuration file, and the gate environment holds no `KILN_*` variable.
- What remains is a difference by design, already limit (5): Kiln parses at `-fclang-compat=22` from its own predefines tables (`resource/predefines/<triple>.<std>.txt`), the oracle is clang 19. A `-dM -E` comparison today would need an allow-list of expected differences, which is a model of two compilers and would rot.

So `clang -dM -E` is **not** added. It becomes a real equality check only if a later package runs Slip at `-fclang-compat=19`; Kiln has both the level and `-dM`. That package is limit (5)'s, not this unit's.

Cost of what is added: four clang runs on an empty file, 0.07 s together (P7), and four Kiln parses of an empty file inside one `slip toolchain --json`.

### D6. No Kiln record for clang's resource directory

Re-check c proposed asking Kiln for the selected LLVM's `lib/clang/<N>` and requiring the oracle's resource directory to equal it. Not adopted: after D3 the oracle's resource directory is whatever the identified binary computes, and nothing can move it. `-print-resource-dir` is not called and the `-resource-dir` word of clang's `-cc1` line is no longer read (N-4 goes away with the code).

## 3. Kiln's side: whose answer

`slip_kiln` emits the final lists. xtask builds, slices and concatenates nothing (N-2).

- For each `F`, `slip_kiln` parses an empty C++ file with the command `clang++ F -x c++ <file>` through the same parse entry the transform uses (`parse_observer_with`, `ParseOptions::lookups`), and reports Kiln's lookup-log search list: `LookupLog::list` and `LookupLog::angled_start`. `slip_kiln::Lookups` gains `angled_start` for this (Kiln already records it).
- Why the parse and not `Toolchain::system_include_specs`: the present code builds a `SystemIncludes` by hand, with its own `Toolchain::new_in` and its own `clang_major`. That is a second description of what a parse does and can drift from it. Kiln's driver glue (`toolchain_of`) is private; the lookup log is what Kiln records about the search list a parse really used. Kiln also drops missing and duplicate directories itself there (`SearchList::build`), so Slip's `is_dir` filter is not applied to these lists.
- The builtin tag comes from parsing with `-nobuiltininc` too. That is Kiln's own switch, used the same way on the oracle. It is still a second question where one record would do, so it goes in the ledger with request KR-1 as its removal.
- Real paths for the comparison are taken in xtask (`slip_spelling::real_path`), on both sides alike. That is the file system's answer about identity, not a model.

`slip toolchain --json` changes:

- adds `clangxx`: string or `null`;
- adds `search`: an array of four objects `{"flags": [...], "quote": [...], "angled": [...]}`, in the table's order, paths as Kiln's log spells them;
- removes `system_include_dirs` (round 2), which nothing reads any more, and `default_stdlib` if nothing reads it.

`libcxx_include_base`, `libcxx_include_dirs`, `libstdcxx_include_dirs` stay for the `host:` line and the existence checks, still from ledger row 94's slicing until the pin has Kiln WP-4157. So that a label cannot describe something other than what is used, preflight also requires each directory of `libcxx_include_dirs` to be in the `-stdlib=libc++` list and each of `libstdcxx_include_dirs` in the default list.

xtask requires `search` to hold exactly its own four flag sets, in order, and gives the oracle the flags the JSON reports.

The `host:` line gains `; kiln.clangxx=<path>` at the end (`none` when `null`).

## 4. The oracle's side: whose answer

- The search-list block of `clang -v` is clang's own report and is acceptable: it is line-oriented, delimited by fixed lines, one directory per line. A line that is not one leading space and a path (for example a `(framework directory)` suffix), a missing delimiter, or a non-zero exit fails closed.
- `Selected GCC installation:` from the same output stays.
- **Not acceptable, and deleted:** reading the `-cc1` command line (`parse_clang_resource_include_dir`, with its own unquoting), and `strip_clang_resource_include`. Also deleted because check 3 covers them: `extract_leading_cxx_dirs`, the `-nostdinc++` runs, `check_preflight_kiln_default_stdlib`'s and `check_preflight_kiln_libcxx`'s list comparisons, `check_preflight_kiln_system_includes`.
- No model of clang's driver in xtask: xtask never computes where a directory should be. It asks clang with and without `-nobuiltininc`.

## 5. The class's closing invariant

Rule (b) judges the next round against this text.

> **In the gate, the oracle is the clang++ of the LLVM installation Kiln selected (same real path), started only by `clang_command`: an exact environment (`TMPDIR`), `--no-default-config`, and the arguments xtask gives it. Preflight observes it through that same constructor. For the four probe commands, Kiln's lookup-log search list and clang's printed search list are both quote-empty and are equal as ordered real paths once each side's single run of builtin directories, told by its own `-nobuiltininc`, is replaced by a marker.**

In the class (a wrong `ok` here reopens it): anything reaching the oracle or Kiln through `PATH`, the environment, a configuration file, a wrapper or other program that is not the identified file, or arguments not from xtask; and any difference in the four compared lists that preflight passes.

Out of the class (written limits, §7): replacing or editing a file inside the LLVM installation Kiln selected or inside a compared directory; differences by design between the two compilers (builtin header contents, predefined macros, compatibility level); what a test's own command flags do; runs outside the gate.

## 6. Fix-round-3 contract for neon

Bug class: **the gate describes a toolchain other than the one the transform uses.** Kiln is mutable and there is no fix-up infrastructure: a missing Kiln record is a request, not a patch in Slip. No second reader.

Start by merging `origin/main`.

### Items

1. **`oracles::clang_command`** (D1): `env_clear()`, `TMPDIR` only; `--no-default-config` first; documented to take an absolute program path. `spec/harness.md` §6.4 says so, and that a compiler needing more environment, or older than clang 16, is not supported as the oracle.
2. **Preflight's oracle runs go through `clang_command`** (D2), in a scratch directory under the gate's work directory, removed afterwards.
3. **`slip_kiln`** (§3): `Lookups::angled_start`; the four probe parses; `clangxx` from `find_tool(Tool::Linker)`. No `SystemIncludes` literal is used for the `search` lists.
4. **`slip toolchain [--json]`** and `spec/exec.md` §8.15: `clangxx`, `search`; `system_include_dirs` removed.
5. **Preflight** (D3, D4): the identity check; checks 1 to 3; the label-membership check of §3; the deletions of §4. All failures are reported together.
6. **`host:` line:** `kiln.clangxx`, with `parse_host_line` and §2's format text.
7. **`spec/harness.md` §2:** the preflight paragraph rewritten as the invariant of §5; limit (1) reworded (a wrapper for `clang++-19` is now refused; `clang-19` and the other tools are still only recorded); limits L1 to L7 of §7 added. §6.4's preflight sentence follows.
8. **Ledger** (`docs/requests/kiln-workarounds.md`): a row for the `-nobuiltininc` second parse (removal: KR-1) and one for `Tool::Linker` standing for "the selected LLVM's clang++" (removal: KR-2). Row 94 unchanged.
9. **Test hygiene (from the incident of §0):** a test that makes a symbolic link to the host compiler never opens that link's path for writing. Wrapper files are created with `create_new` in a directory the test just made, and a link directory is never reused for a wrapper.

### Permanent non-`zz` tests

Each real-wrapper test asserts the **identity** message. Where the list comparison must also fire, it asserts that message too.

| Test | What it shows |
|---|---|
| `wp257_oracle_nobuiltininc_fails_preflight` | Wrapper `exec <real> -nobuiltininc "$@"` first on `PATH`. Verdict change: run as the oracle is, it rejects `#include <stddef.h>` and the real one accepts. Preflight fails with the identity message **and** the builtin-slot message. |
| `wp257_oracle_moved_resource_dir_fails_preflight` | Wrapper adding `-resource-dir D`. Verdict change: it accepts `#include <only_in_res.h>`, the real one rejects. Preflight fails with the identity message. The test states that the lists compare equal, so identity is the only check here. |
| `wp257_relative_cpath_entry_fails_preflight` | Wrapper `CPATH=zz_rel exec <real> "$@"`, `zz_rel` absent from the repository root. Verdict change in a tree that has `zz_rel/only_rel.h`. Preflight fails with the identity message. |
| `wp257_oracle_spawn_has_exact_environment` | No wrapper. With `CPATH`, `CPLUS_INCLUDE_PATH`, `CCC_OVERRIDE_OPTIONS` set in the caller: (a) a stand-in program started by `clang_command` sees `TMPDIR` and nothing else, and `--no-default-config` as its first argument; (b) the real `clang++-19` through `clang_command` rejects `#include <only_rel.h>` with `CPATH=zz_rel` and the directory present; (c) with `--config-user-dir=<dir>` in the command and a `clang++.cfg` there defining a macro, the macro is not defined. |
| `wp257_preflight_probes_use_the_oracle_spawn` | A stand-in `clang++-19` records each preflight run: every one has `--no-default-config` first, `-fsyntax-only`, and only `TMPDIR`. |
| `wp257_builtin_slot_is_compared` | Fake host, identity satisfied. Each fails: the oracle has no builtin entry; Kiln has none; the slot before the C++ directories; after `/usr/local/include`; last; two separate runs on one side; a `-nobuiltininc` list that is a reordering and not a removal. Passes: Kiln's run of two against the oracle's run of one at the same place. |
| `wp257_search_table_is_exact` | Fake host: `search` missing a flag set, with one extra, in another order, a non-empty `quote` on Kiln's side, `clangxx` `null`. Each fails closed. |
| `wp257_host_labels_are_in_the_compared_lists` | Fake host: a `libcxx_include_dirs` entry absent from the `-stdlib=libc++` list fails; the same for libstdc++. |
| `slip_kiln`: `host_toolchain_search_lists_come_from_the_parse` | The internal function, given the extra flag `-isystem <dir>`, reports `<dir>` in the list; with `-nostdinc` the list is empty. A hand-built `SystemIncludes` cannot do either. |
| `slip_cli`: `wp257_toolchain_cli_json_and_text_reflect_kiln_selection` (extended) | `clangxx` and the four `search` entries, on the real host: the builtin run is non-empty and `quote` is empty. |

The existing tests keep their names and stay green, moved to the new JSON: `wp257_oracle_idirafter_fails_preflight`, `wp257_oracle_iquote_fails_preflight`, `wp257_oracle_default_stdlib_differs_from_kiln_fails_preflight`, `wp257_oracle_without_gcc_fails_preflight`, `wp257_default_cxx_list_is_compared_whole_and_in_order`, `wp257_libcxx_list_is_compared_in_order`, `wp257_fr2_bug_class_variant_probes`, `wp257_relative_path_entry_fails_preflight`, `wp257_host_line_matches_slip_toolchain_verbatim` (now with `kiln.clangxx`) and the rest. Each real-wrapper one asserts its own comparison message beside the identity message.

### Mutants that must die (isolated, SHA-256 before and after, killing test named)

| Mutant | Must be killed by |
|---|---|
| M-ID: skip the identity check | `wp257_oracle_moved_resource_dir_fails_preflight` |
| M-ID2: compare identity as spelled, not as real paths | `wp257_host_line_matches_slip_toolchain_verbatim` (the real host fails) |
| M-SLOT: drop builtin entries from both lists before comparing (round 2's behaviour) | `wp257_oracle_nobuiltininc_fails_preflight`, `wp257_builtin_slot_is_compared` |
| M-SLOT2: require only that a slot exists, not where | `wp257_builtin_slot_is_compared` |
| M-PURE: accept a `-nobuiltininc` list that is not a pure removal | `wp257_builtin_slot_is_compared` |
| M-ENV: no `env_clear()` in `clang_command` | `wp257_oracle_spawn_has_exact_environment` |
| M-CFG: no `--no-default-config` | `wp257_oracle_spawn_has_exact_environment` |
| M-SHAPE: preflight starts clang without `clang_command` | `wp257_preflight_probes_use_the_oracle_spawn` |
| M-TABLE: accept a `search` array that is not the table | `wp257_search_table_is_exact` |
| M-KILN: `search` lists built from `system_include_specs` and not the lookup log | `host_toolchain_search_lists_come_from_the_parse` |
| ME, MF, MG, MC, MD, MR1, MR3 of rounds 2 and c, in their new places | the tests that killed them before |

### Variant probes neon runs and lists (class: the gate describes another toolchain)

For each: what preflight says, which check says it, and, for a wrapper, whether the lists alone would have caught it.

- Wrappers adding: `-nobuiltininc`; `-resource-dir`; `-D`; `-U`; `-std=`; `-include`; `-imacros`; `-fms-extensions`; `--sysroot`; `-isysroot`; `-ivfsoverlay`; `-working-directory`; `--config=<file>`.
- Wrappers setting: relative `CPATH`; absolute `CPLUS_INCLUDE_PATH`; `CCC_OVERRIDE_OPTIONS`.
- Not the file: a copy of the real driver; a hard link; a link to another program. A symbolic link to the real driver in another directory must pass, with unchanged verdicts.
- Caller's environment with no wrapper, through `xtask transform` run directly: the three include variables and `CCC_OVERRIDE_OPTIONS` change no verdict.
- Kiln's side, `slip toolchain --json` run directly: `KILN_RESOURCE_DIR` naming an empty directory (no builtin run reported); a fake LLVM 19 prefix whose `bin/clang++` links to the real driver and whose `include/c++/v1` is another directory (identity passes, the list comparison fails); the same with `include` linking to the real one (passes, and that is right).

A probe whose result is not the one this design predicts is reported as such, not adjusted.

### Gate

`cargo test -p xtask`, the touched `slip_kiln` and `slip_cli` suites, clippy, then the full `cargo xtask ci` under `scripts/env.sh`. Not trusted base; an independent Opus review as before.

## 7. Residue: written limits for `spec/harness.md` §2

- **L1, files (extends limit 4).** Identity is a path and clang's own report of its installation (`InstalledDir:`), not contents. A wrapper at the selected installation's `bin/clang++` that runs another clang is refused (WP-283), but a changed driver that still reports the selected directory (a binary rebuilt in place, or a wrapper running clang with `-no-canonical-prefixes` and its own path as `argv[0]`), or changed files inside a compared directory or inside either resource directory, are not seen. The canary still fails an oracle that cannot reject.
- **L2, builtin headers.** Kiln's and clang's builtin headers are different files by design. Preflight compares where they are searched, not what they hold; a header only one of them ships resolves differently.
- **L3, predefined state (limit 5, widened).** Predefined macros, the default language standard, default `-f` settings and the target triple are each tool's own and are not compared. Kiln parses at `kiln.clang_compat=22`, the oracle is clang 19.
- **L4, four commands.** Preflight compares C++ with the default library and with libc++, with and without builtin headers. What a test's own command flags change (`--sysroot`, `-isysroot`, `-nostdinc`, `-nostdlibinc`, `--gcc-toolchain`, `--target`, `-resource-dir`, its own search directories) is decided by each tool's driver and compared by no one. C commands are not probed.
- **L5, directories, not headers.** Lists are compared as real paths of directories. Per-header effects beyond order (a file changed between preflight and a compile, a directory replaced after preflight) are not seen; the `transform` step still must print the `host:` line's compiler path and version.
- **L6, outside the gate.** A direct `xtask transform`, with or without `SLIP_CLANG`, gets the spawn shape of D1 and nothing else: no identity, no comparison. Kiln's own variables (`KILN_RESOURCE_DIR`, `KILN_LLVM_DIR`) work there as before.
- **L7, other tools.** Identity covers `clang++-19` only. `clang-19` and the remaining tools are recorded or required, not identified.
- **L8, `--quick`.** The commit tier's `test` step identifies no oracle (WP-283).
- **L9, the test crates' processes.** What the compiler checks is that a test crate starts a process only through `tests/common/` and starts the oracle only in the constructor's shape (`spec/harness.md` §3.2). It does not see what a process does once started: a test that passes a compiler's name inside a shell command (`proc::tool("sh")` with `-c`), or starts a copy of a compiler under another name, runs it unidentified and in the test's environment. No lint looks for these by name. `Subject`s (`crates/slip_script/tests/header.rs`'s `g++` and other clangs) are not identified. `InstalledDir:` is checked for the four probe commands, not for each test's own flags (L4), and a test's own `-B`, `--ld-path` or `-fuse-ld=` chooses its linker. `xtask`'s own tests start stand-ins and clang as the subjects of the harness they test and are outside the rule.
- **L10, the build's linker and conductors.** `corpus rename --build` identifies both CMake drivers; `cmake`, `make`, `patch`, the shell, `python3`, the archiver and **the linker** are the first of their names on `PATH` and are not identified. A silent `ld` earlier on `PATH` links anything. The compiles of a build carry no report of their own; their flags are the database's, which Kiln's driver accepted (`spec/harness.md` §6.5 check 1).

**WP-283 amendment (D1 and D3 made to hold).** D1's single constructor now covers the test crates too (`tests/common/oracle.rs`, the same shape, `-fuse-ld=lld` added for a link), held by the `oracle-spawn` lint, and the gate's `test` and `kiln` steps identify the oracle before any test binary runs, as `transform` and `clang-lint` do. D3 gains one check that covers the gate and the corpus judges: clang's `InstalledDir:` must be the directory of `realpath(kiln.clangxx)`, per probe command in the gate and per verdict run in the judges (each adds `-v` and its own report counts, so the check and the verdict are one process), so neither a wrapper Kiln itself selected nor `-no-canonical-prefixes` through a link elsewhere passes. Each step also repeats preflight's two LLVM-major checks. Fix round 1: the corpus judges (`corpus rename --accept` and `--build`, `corpus migrate`) identify each driver with the gate's own function (`ci::oracle_identity_failures` on the same four `-v` probes), not a subset of it; `--build` identifies both CMake drivers in every mode and runs `cmake` and `make` in an allowlisted environment; test scripts are handed the oracle's path and run it in D1's shape; the `oracle-spawn` lint is a tripwire, not a dataflow proof.

[Design 283r](283r-closed-world.md) extends the construction of D1 to
builds and test crates and moves enforcement from the `oracle-spawn`
name list to the compiler.

## 8. Kiln request text (for kiln-helper; it cannot read Slip's repository)

**KR-1 (record; small). Say where each search directory comes from.**
Slip's gate must tell which directories of a realized search list are the builtin (resource) ones, to compare Kiln's list with `clang -v`'s. Today it parses the same empty file twice, with and without `-nobuiltininc`, and takes the difference. Please record an origin for each toolchain directory: `Toolchain::system_include_specs` knows it when it pushes the entry (C++ standard library, resource directory, system, extern-C system), `SearchDirSpec` has only `toolchain: bool`. Wanted: an origin on `SearchDirSpec`, carried to `SearchDir`, and into `LookupLog` beside `list` (one origin per entry). Repro of the need: `kiln++ -x c++ -fsyntax-only empty.cpp` and the same with `-nobuiltininc`; the two lists differ by `<resource>/include-clang22` and `<resource>/include`, and nothing in the log says those two are the resource directory's.

**KR-2 (record; tiny). Name the selected LLVM's clang driver.**
Slip's gate checks that its clang oracle is the `clang++` of the LLVM installation Kiln selected. It uses `Toolchain::find_tool(Tool::Linker)`, which is that path today but is named for the link step. Please add an accessor that states the meaning, for example `Toolchain::clang_driver() -> Option<PathBuf>`: `<llvm>/bin/clang++` of the selected installation, `None` without one. No behaviour change.

**KR-3 (record; small, lower priority). The realized search list for an argument vector, without a parse.**
`toolchain_of(args)` is `pub(crate)`, so a client that wants "the search list Kiln would use for this command" must either parse a file and read the lookup log (what Slip does now) or rebuild the driver's glue from `Toolchain::new_in`, `select_gcc`, `Job::search_specs` and `SearchList::build`. Wanted: one public function from parsed `Args` to the realized `SearchList` (with KR-1's origins), using the driver's own `toolchain_of`.

**KR-4 (question, design part; no work asked yet).**
At `-fclang-compat=19`, is `kiln++ -E -dM -x c++ /dev/null` meant to equal `clang++-19 -E -dM -x c++ /dev/null` exactly, for `-std=c++17/20/23` on the host triple? If yes, Slip may later run its gate at that level and compare the two outputs. If not, which differences are intended?

No request for the selected LLVM's `lib/clang/<N>` directory (D6).

## 9. What must NOT be built

- No flag-by-flag or variable-by-variable refusal list in preflight (`CPATH` set, `-resource-dir` seen, and so on). The inputs are fixed by D1 to D3 instead.
- No reading of clang's `-cc1` line, no `-print-resource-dir`, no computed `<resource-dir>/include`, no stripping of any entry.
- No slicing, concatenating, filtering or de-duplicating of Kiln's lists in xtask, and no hand-built `SystemIncludes` behind `search`.
- No `-dM -E` comparison and no allow-list of macro differences.
- No comparison of builtin header contents, and no pin between Kiln's resource directory and clang's.
- No per-test-command comparison in the transform runner (L4 is a limit).
- No change to how `xtask transform` finds its compiler outside the gate, and no identity check there.
- No normalizing or comparing of target triples.
