# Design 283r: every verdict process is built from nothing (Fable revisit of WP-283, triggers (a) and (b))

2026-12-05 02:17 ET. Subject: PR #111, branch `wp/283-oracle-identity`, head `5840a6e7c`. Reads: `docs/wp/WP-283.md`, `spec/harness.md` §2, §3, §6.4, §6.5, Design 257r, the two review reports, the re-check 1 probes (`4ad811402`), PR #116's spawns, Kiln `origin/main` `444a6c6db` and Slip's Kiln pin `07530ba1e`.

Fixtures and measured outputs are in `283r-fx/` beside this note:

| File | What |
|---|---|
| `283r-fx/build-probes.sh`, `283r-fx/build-probes.out` | real cmake 3.31.6, GNU make 4.4.1 and clang 19.1.7 on two tiny projects (`283r-fx/proj-ok`, `283r-fx/proj-bad`): what a caller's variables do to a build, and what a constructed environment does |
| `283r-fx/config-probes.sh`, `283r-fx/config-probes.out` | clang's default configuration files (`283r-fx/cfg-farm/clang++.cfg`), and what a Kiln main `kiln++` says of the flags that name them |

Nothing in Slip or Kiln was edited and cargo was not run. What I did not run is marked "not run" where it matters.

## 1. Why the rounds do not converge

Each round answered a finding with a list of bad things: variables to keep, compiler names, launcher names, lint token shapes. Each review then found a thing not on the list. Three lists are open sets, so they cannot be finished:

| List | Where | Why it is open |
|---|---|---|
| "the caller's `MAKEFLAGS` is the jobserver" | `rename.rs` `build_command` | a caller's value is passed whole; what it may hold is make's whole option language. Measured (`283r-fx/build-probes.out`): `n`, `i`, `--ignore-errors`, `t` turn a build that cannot compile into exit 0 (`t` even leaves a file named like the executable); `-- CXX_FLAGS=…` injects flags. So do `GNUMAKEFLAGS=n` at make, and `CXXFLAGS` or `CCC_OVERRIDE_OPTIONS` if the environment were inherited (F1, F3, F4). |
| the names and shapes of the `oracle-spawn` lint | `xtask/src/lint/oracle_spawn.rs` | it approximates dataflow over tokens. Imports, aliases, helpers, claim constructors and scripts are each another shape. |
| "the probes use `--no-default-config`" | identification | the build's compiles are other processes with other arguments. |

Design 257r already said what converges: a process has five inputs (program file, arguments, environment, default configuration files, working directory); fix four by construction and identify the fifth. WP-283 applied that to the direct clang spawns and then extended the *checks* to new kinds of process (a make build, a test's link, a script) without extending the *construction*. This note extends the construction, and replaces each open list by a closed one: a value built from typed parts, or a rule the compiler checks.

The rule for every decision below: **nothing of the caller's passes through verbatim, and nothing is recognised by its name.** A leak then shows as a refusal (loud), not as an acceptance (silent).

## 2. Decisions

### D1. Three kinds of process, one constructor each

Every process a gate verdict or a corpus judge's verdict depends on is one of these, and is started only by that kind's constructor.

| Kind | Processes | Program | Environment | Configuration files | Identity |
|---|---|---|---|---|---|
| **Oracle** | clang compiling or linking; the linker it starts; an installation tool (`llvm-nm`) | a file of the LLVM installation Kiln selected | `TMPDIR` only | `--no-default-config` first | D2 |
| **Build conductor** | `cmake`, `make`, `patch`, `df`, and what they start (`sh`, `python3`, binutils, tools the build builds, and the identified drivers) | first of its name on the judge's `PATH`, all of whose entries are absolute | the build environment (D3), built from nothing | `CLANG_NO_DEFAULT_CONFIG=1` reaches every compiler it starts | not identified (limit L7), except the drivers, D2 |
| **Subject** | `slip`, stand-ins, a program the oracle linked, another compiler a test examines | the test's or the harness's own | the test's own, or `TMPDIR` only for a linked program and another compiler | not applicable | none: its result is what is tested |

Constructors: in `xtask`, `transform::oracles::clang_command` (exists) and `corpus::build_env::BuildEnv::command` (new, D3). In test crates, `tests/common/oracle.rs` and `tests/common/proc.rs` (D5).

### D2. Identity (question 1)

**What establishes it, and where.** One function, `ci::oracle_identity_failures`, stays the only identification of a driver; `corpus::judge::identify` stays the only caller for judges. Fix round 1 got this right and nothing here changes it. Added:

1. **The report of every run that has one is read whole for identity.** A verdict run already carries `-v`. `Identified::check_run` must also refuse a `Configuration file:` line (measured, `283r-fx/config-probes.out` P6: a `--config=<file>` in a unit's flags is read even under `--no-default-config`). The gate's four probe reports get the same refusal. This is free: the same bytes, the same process.
2. **A build's drivers are probed once more in the shape the build runs them** (257r D2: observe through the constructor you run with): `BuildEnv::command(driver)` with `-v -fsyntax-only` on an empty file of the driver's language, no `--no-default-config`. It must exit 0, report the identified `InstalledDir:` and no `Configuration file:`. This proves `CLANG_NO_DEFAULT_CONFIG` works for this clang, in this environment, before anything is configured.
3. **Link.** The link oracle is the identified driver with `-fuse-ld=lld`: clang then runs `<InstalledDir>/ld.lld` and needs no `PATH` (measured E4). Without it the linker is the first `ld` on `PATH`, and a silent `ld` makes a link with an undefined symbol exit 0 (E2). Test crates link only through `Oracle::link` (D5), which has no `PATH`.
4. **Run.** A program the oracle linked is a subject started by `proc::built`: absolute path, `TMPDIR` only. Its identity is "the file the link just wrote"; what must not vary is its environment (`LD_PRELOAD`, `LD_LIBRARY_PATH`).
5. **Tool.** `Oracle::tool(LlvmTool::Nm)` is `<InstalledDir>/llvm-nm`, `TMPDIR` only. `LlvmTool` is a closed enum; a new tool is a new variant, reviewed.

**What should be a Kiln record instead of a Slip probe.**

- Already Kiln's, already consumed: `clangxx`, `llvm_major`.
- **Already Kiln's at Slip's pin, not consumed:** `kiln_driver::search_list(&Args)` (Kiln WP-4220), `LookupLog::list_origins` / `SearchDirOrigin` (WP-4218), `Toolchain::clang_driver()` (WP-4219). All three are in `07530ba1e`. So re-check 1's N-2 (per-unit search lists) needs **no Kiln work**. `slip_kiln/src/toolchain.rs` still parses an empty file four times and the gate still tells the builtin directories by a `-nobuiltininc` twin: that is re-derivation of a record Kiln has, and it goes (follow-up A, §8). It is not in fix round 2, because it changes `slip toolchain --json` (a product command) and the judges' flow.
- **Missing in Kiln:** the identity of the compiler a compile command names (Kiln WP-4485, filed) and what Kiln does about that compiler's default configuration files (silently nothing today). KR-283r-1 and KR-283r-2 in §6.

**Where identity ends up (follow-up A).** Every verdict run's `-v` report already holds the version banner, `InstalledDir:`, the configuration files, the GCC selection and the search list of *that* command. With Kiln's per-command search list and origins, each run is checked against Kiln's record for the same arguments, in the process whose verdict is used. The four probes per driver disappear, limit L4 closes for judged units, and the cost falls below main's. Until then the four probes stay.

### D3. Environment (question 2): built from nothing, and make stays

**Built from nothing.** `xtask/src/corpus/build_env.rs`, one type:

```rust
/// The environment of every build conductor xtask starts. No field is public
/// and there is no way to add a variable after `new`.
pub struct BuildEnv { vars: BTreeMap<OsString, OsString> }

impl BuildEnv {
    /// `PATH` = `path` (every entry absolute, else `Err`), `TMPDIR` = `tmp`,
    /// `PYTHONDONTWRITEBYTECODE=1`, `CLANG_NO_DEFAULT_CONFIG=1`, and, with a
    /// jobserver, `MAKEFLAGS=--jobserver-auth=fifo:<path>`: that one word.
    pub fn new(path: &OsStr, tmp: &Path, jobs: &Jobserver) -> Result<BuildEnv, String>;
    /// `Command::new(program)`, `env_clear()`, exactly `vars`.
    pub fn command(&self, program: &Path) -> Command;
    pub fn vars(&self) -> &BTreeMap<OsString, OsString>;
}

/// Where a build's `make` takes its jobs from.
pub enum Jobserver { Fifo(PathBuf), None }

impl Jobserver {
    /// `slip_exec::jobserver::fifo_from_makeflags` of the caller's
    /// `MAKEFLAGS`; the path must be absolute, UTF-8, a fifo, and hold no
    /// ASCII white space, `$`, `\`, `'`, `"` or `#` (else `Err`: a path make
    /// would split into words, G1). No fifo word: `None`.
    pub fn of_caller(makeflags: Option<&OsStr>) -> Result<Jobserver, String>;
}
```

- The caller's `MAKEFLAGS` is read for one thing, the fifo's path, by the function the product already uses, and a new value is rendered. Nothing else of it survives. Measured: the single word bounds make to the fifo's tokens and returns them (C2, C3; `--jobserver-auth=fifo:<path>` alone, with no `-j`, is enough for GNU make 4.4.1).
- `Jobserver::None` (no `MAKEFLAGS`, a descriptor form, no fifo word): no `MAKEFLAGS` at all, make runs one job, and the step line says `no jobserver fifo: make runs one job`. A path that fails the checks is an error of the command (exit 2), not a silent `None`.
- `PATH` is the one value of the caller's. It is where the conductors are found, so it cannot be built from nothing without Slip owning a tool farm for every program an LLVM configure may start; that list is open, and getting it wrong changes the configuration silently. It is checked instead: every entry absolute (the gate's own rule), else the command stops.
- **Every** conductor of checks 5 and 6 goes through `BuildEnv::command`: `cmake`, each `make`, and also `patch` and `df`, which today inherit the caller's environment (`rename.rs` `build_in`, `Command::new(&patch)`).
- **Corpus preparation** (`cargo xtask corpus`, `xtask/src/corpus.rs`: configure, generate) uses the same `BuildEnv`. Otherwise "the copy is configured as the corpus is" is false in the one input the stamp does not record (F3: a `CXXFLAGS` at configure is baked into every compile).

**Make stays.** I considered compiling the compilation database's commands through `clang_command` instead of `make all`. Rejected:

1. The database holds compile commands only. The check that a rename did not split a declaration from its definition across translation units is the *link*, and the link commands exist only in the build system.
2. The generated sources (`generate`, §8.3) come from tools the build compiles and links first. A build system must run in any case; removing `make all` would leave `make <generate targets>` with every property of this class.
3. xtask reading a build system to recover link lines would be a second implementation of cmake.

So the build is the corpus's own recipe, and what is fixed is everything around it.

**What check 5 then proves.** "The corpus's own build recipe, applied to the patched copy by the `cmake`, `make` and binutils of a `PATH` whose entries are absolute, in an environment Slip built from nothing, with both CMake drivers identified as Kiln's (and shown to read no default configuration file in that environment) before anything is configured, exits 0 at every step." It does not prove: each compile's own `InstalledDir:` (there is no report; the flags are the database's, which Kiln's driver accepted in check 1: a flag Kiln does not know, such as `-no-canonical-prefixes` or `--config=`, excludes the unit, measured K lines of `283r-fx/config-probes.out`); the identity of the conductors (L7); **the linker's identity** (new limit L10: the build links with the first `ld` on `PATH`, E2). L10 is closed by follow-up B (§8), which needs a corpus re-configure and so is not in this round.

### D4. Configuration files (question 3): both, each where it reaches

| Process | Mechanism | Why |
|---|---|---|
| direct oracle spawn (xtask, test crates) | `--no-default-config` as the first argument (as today) | visible in the command, per process |
| every compiler under a build | `CLANG_NO_DEFAULT_CONFIG=1` in `BuildEnv` | the only channel that reaches a cmake-driven compile without changing the compilation database (a `-D CMAKE_CXX_FLAGS` would put the flag in every database entry, and Kiln's driver refuses `--no-default-config` as unknown, K lines). Measured P5, P8: the variable stops default files from the binary's directory and from a user directory. D2's build-shape probe shows it works for the driver at hand (it needs clang 16 or later, as `--no-default-config` does). |
| every run with a `-v` report | a `Configuration file:` line is a refusal | catches a file *named* by a unit's flags, which neither mechanism stops (P6), and shows the first two work |

A probe that only refuses `Configuration file:` (re-check 1 SF-2's first option) is not enough alone: which default file clang looks for depends on the command (`<triple>-clang++.cfg` with `--target`), so one probe does not speak for other commands. Honest note on SF-2's exposure: with the driver given to cmake as it is today, a `clang++.cfg` beside a *link* to the driver is not read by the build (clang takes its directory from the real path, D1 of `283r-fx/build-probes.out`); the files that would be read are those in the real installation directory or in a distribution's system directory (`/etc/clang` on Fedora), which I could not create here. The variable covers both.

### D5. Enforcement (question 4): by the compiler, not by a token list

Three parts. The first two are checked by rustc; the third is a rule about which files exist.

**E1. Only `tests/common/` can start a process (a clippy rule, resolved by the compiler).**

- New `clippy.toml` at the repository root:
  ```toml
  disallowed-methods = [
      { path = "std::process::Command::new", reason = "test crates start processes through tests/common/proc.rs and tests/common/oracle.rs (spec/harness.md §3.2)" },
  ]
  ```
  `cargo clippy --all-targets -- -D warnings` (the gate's `clippy` and `kiln` steps) then refuses every use of that function in every test crate, whatever it is called: a grouped import, an alias, a `type` alias, a fully qualified path, a function value. rustc resolves the name; no token pattern is involved, so there is no evasion by spelling. `Command::new` is std's only constructor of a `Command`.
- Where it is allowed: `xtask/clippy.toml` (new, without the entry: xtask and its tests are the harness, outside the rule as today; clippy takes the nearest file); product crates that start processes in `src/` carry `#![allow(clippy::disallowed_methods, reason = "…")]` at that crate root (it does not reach the crate's `tests/`, which are other crates); the files of `tests/common/` carry `#[expect(clippy::disallowed_methods, reason = "…")]` on each constructor function.
- The `oracle-spawn` lint shrinks to rules that are total:
  1. no file under `crates/*/tests/` has an attribute (`#[…]` or `#![…]`) holding `allow` or `expect` together with `disallowed_methods`, `clippy::all`, `clippy::style` or `warnings`;
  2. no `clippy.toml` or `.clippy.toml` exists but the two above, and the root one holds the entry;
  3. every workspace member's manifest has `[lints] workspace = true` (if the `manifest` lint already says so, cite it), so the level cannot be lowered per crate;
  4. E3 below;
  5. `Oracle::user_config_premise` only in `config_dirs_refused` of `crates/slip_cli/tests/g1.rs` (kept as it is).
- **Deleted** from `oracle_spawn.rs`: `names_compiler`, `compiler_ident`, `LAUNCHERS`, `FINDERS`, `finder_at`, `bindings`, `not_compiler`, `aliases`, the "file holds a compiler's path" rule, the script word rule, and their tests' expectations (the tests are kept and inverted onto E1 and E2, §5).
- The ~95 `Command::new(…)` in 36 test files become `proc::program(…)` or `proc::tool("…")` (mechanical). `Command` stays nameable as a type; only its constructor is not.

**E2. The oracle is a type only its module can make.** `tests/common/oracle.rs`:

```rust
pub struct Oracle { driver: PathBuf, installed: PathBuf }   // private fields, no Deref, no AsRef<Path>

/// The first executable `clang++-19` on the test's `PATH` (the one the gate's
/// `test` and `kiln` steps identify); `installed` is the directory of its real
/// path. One per process (`OnceLock`). Panics if there is none.
pub fn oracle() -> &'static Oracle;

impl Oracle {
    pub fn compile(&self) -> Command;              // D1 shape: absolute, TMPDIR only, --no-default-config, -fno-crash-diagnostics
    pub fn link(&self) -> Command;                 // compile() + -fuse-ld=lld
    pub fn tool(&self, tool: LlvmTool) -> Command; // <installed>/<tool>, TMPDIR only
    pub fn user_config_premise(&self) -> Command;  // as today, one caller
    /// The driver's path as data, for a compile command a test writes into a
    /// database or passes to `slip`. `proc::program` and `subject` refuse it.
    pub fn as_command_word(&self) -> &Path;
}
pub enum LlvmTool { Nm }

/// Another compiler a test examines (`g++`, another clang): found by name on
/// PATH, never the oracle (refused by value). TMPDIR only.
pub struct Subject(PathBuf);
pub fn find_subject(names: &[&str]) -> Option<Subject>;
pub fn find_subject_on(path: Option<&OsStr>, names: &[&str]) -> Option<Subject>;
impl Subject { pub fn command(&self) -> Command; pub fn path(&self) -> &Path; }
```

and `tests/common/proc.rs`:

```rust
/// Any other process. Refuses, by panic, a program whose real path is the
/// oracle's driver or lies in the oracle's installation directory: the value
/// is checked, not the expression that produced it. The environment is the
/// test's own.
pub fn program(program: impl AsRef<OsStr>) -> Command;
/// `program` for a name looked up on PATH (`sh`, `patch`, `git`, `kill`, …).
pub fn tool(name: &str) -> Command;
/// A program the oracle linked: absolute path, TMPDIR only.
pub fn built(exe: &Path) -> Command;
```

  - `command(clang: &Path)`, `link(clang: &Path)`, `subject(path)`, `non_compiler(program)`, `clangxx()`, `find`, `find_on` are removed. A path cannot be turned into an oracle, and an oracle cannot be turned into a `Command` except by its four methods.
  - Re-check 1 SF-1's shapes: `oracle::non_compiler(&clang)` and `oracle::subject(&clang)` no longer type-check; the nearest thing that does, `proc::program(oracle().as_command_word())` or `proc::program("clang++-19")`, panics when it runs (the real path is compared). `use common::oracle::{self, clangxx}; Command::new(&bin)` and `use common::oracle as o` fail E1 at `Command::new`, whatever the argument.
  - The value check in `program` and `Subject` is about one file and one directory, not about names. With no `clang++-19` on `PATH` there is nothing to compare and nothing is refused.

**E3. Scripts: forbidden.** No file under `crates/*/tests/` or `tests/common/` has the extension `.sh`, `.bash`, `.zsh` or `.pl`, or starts with `#!`, except the generator files listed by path in the lint (today `crates/slip_digest/tests/gen/*.py`, which no test runs). `prove-clang.sh` goes: the test runs the oracle itself (`Oracle::compile`) and does in Rust what the awk program does with clang's diagnostics (one line format, `<file>:<line>:<col>: <kind>: <text>`; this reads clang's output, not C++). A script cannot be handed the oracle, because the oracle is not a path (re-check 1 N-3).

**What stays outside (limit L9, rewritten).** A test can still write `proc::tool("sh").arg("-c").arg("clang++-19 …")`, or copy a compiler under another name. No static rule sees inside a string, and I do not propose one: that is the list again. It is caught at run time by follow-up C (an exec census), or by review of the spawn census (D7). Reviewers are told so in the spec text (§4), so that a new spelling of this limit is not a finding against the rule.

### D6. Cost (question 5)

- **`corpus_migrate` (1.97×; 1.69× on main's 50 tests).** Accept re-check 1 Q4's fixture-side probe cache with its five conditions, amended:
  1. the key is the canonical driver path, that file's device, inode, size and modification time, and the exact probe flag vectors (Q4.1);
  2. the cache holds the **raw outcome of each probe process** (exit status, standard output, standard error), nothing parsed and nothing compared; `HostInfo` is rebuilt, and `oracle_identity_failures` run, on every call against the current Kiln record (Q4.2, stricter);
  3. only when the canonical path is the host's real clang; stand-ins are never cached (Q4.3);
  4. the seam is a field of the `Env` struct the tests build (`probe_cache: Option<Arc<ProbeCache>>`), `None` in every `main()`, reachable from no environment variable and no argument (Q4.4);
  5. one test per binary runs with `None` and real clang (the identity control), and each verdict run's own `-v` check is never cached (Q4.5);
  6. new: a unit test proves a changed file identity (a copy of the driver's bytes at the same path with another modification time) misses the cache.
  Target: at most 1.3× main on main's 50 tests. If it is still over 1.5× after the cache, stop and report the split (probes, Kiln queries, new tests); do not cache more.
- **`corpus_rename` (1.65×; 1.24× on main's 29 tests).** No cache: its probes are stand-ins. The growth is four new tests of new checks. Ruling: like-for-like is the measure of creep, and new tests are reported as their own line. Fix round 2 adds tests to this binary only where they need its stand-ins; the real cmake, make and clang test goes to a **new** binary (`xtask/tests/build_env.rs`, about 5 s CPU, stated as an absolute cost). Re-measure and report both lines; over 1.5× like-for-like is a stop.
- **Product cost.** Unchanged in this round: four probes and one Kiln query per driver per run, plus one build-shape probe per build driver. Follow-up A removes the probes.
- **E1's cost.** One clippy configuration entry; no extra process. The clippy fixture test (§5) is one clippy run of a crate with no dependencies; measure it and report (expected 1 to 3 s CPU); over 5 s, move it behind the `clippy` step as a gate self-check instead of a test and say so.

### D7. Completeness (question 7)

1. **Environment equality under a hostile caller** (catches the next leaked variable). For each constructor, a test starts it on a stand-in that writes its whole environment (`env -0`), while the *calling* process environment holds every variable of `xtask/tests/fixtures/env-hostile.txt` (make's, cmake's, clang's and the loader's: `MAKEFLAGS`, `GNUMAKEFLAGS`, `MFLAGS`, `MAKEFILES`, `MAKEOVERRIDES`, `CC`, `CXX`, `CFLAGS`, `CXXFLAGS`, `LDFLAGS`, `CPATH`, `C_INCLUDE_PATH`, `CPLUS_INCLUDE_PATH`, `LIBRARY_PATH`, `COMPILER_PATH`, `CCC_OVERRIDE_OPTIONS`, `CLANG_CONFIG_FILE_SYSTEM_DIR`, `SDKROOT`, `CMAKE_GENERATOR`, `CMAKE_TOOLCHAIN_FILE`, `CMAKE_PREFIX_PATH`, `LD_PRELOAD`, `LD_LIBRARY_PATH`, `HOME`, `LANG`, `LC_ALL`, …) **and one variable whose name the test makes up at run time**. The assertion is that the child's environment **equals** the expected map, keys and values. Equality is what makes it total: a variable nobody thought of fails it too. The list file only makes failures readable.
2. **The same through real make** (`283r-fx/proj-ok`'s `envdump` rule): the environment of a build rule equals `BuildEnv`'s map plus make's and the shell's own additions, a closed set (`MAKEFLAGS`, `MFLAGS`, `MAKELEVEL`, `MAKE_TERMOUT`, `MAKE_TERMERR`, `PWD`, `OLDPWD`, `SHLVL`, `_`), and the rule's `MAKEFLAGS` holds no word but `--jobserver-auth=…` (and make's own `-j`, `--jobserver-fds` forms if it adds them: pin what 4.4.1 gives and fail on anything else).
3. **Spawn census** (catches the next unidentified process where E1 allows spawning: `xtask/src`, product `src/`, `tests/common/`). New lint `spawn-census`: `xtask/spawn-census.txt` holds one line per file that may construct a `Command`, `<path> <count> <kind>` with `<kind>` one of `oracle`, `build`, `subject`, `gate` (cargo and the gate's own tools), sorted by path; the lint counts `Command :: new` token runs in those files and fails on any difference, and on such a run in any other file under `xtask/src`, `crates/*/src` or `tests/common/`. A new spawn site is then a one-line diff in a file every reviewer reads, with its kind stated, before anyone hunts for it. (Counts per file in a sorted list: parallel packages touching different files do not conflict.)
4. **Exec census** (run time, total): follow-up C. Not in this round: it needs `strace`, which is not on this host's image, so I could not validate it.

### The closing invariant (rule (b) judges the next round against this text)

> **Every process a gate or judge verdict depends on is an oracle process, a build conductor or a subject (D1), started only by its kind's constructor. An oracle process is a file of the LLVM installation Kiln selected, with an environment of `TMPDIR` only and `--no-default-config`; a judge's verdict run also reports that installation and no configuration file itself. A build conductor runs in `BuildEnv`, in which no value but `PATH` is the caller's and every compiler reads no default configuration file. In test crates, only `tests/common/` can construct a process (checked by the compiler), and the oracle is a type with no path.**

In the class (a wrong `ok` reopens it): a variable of the caller's other than `PATH` reaching any of these processes; a word of the caller's `MAKEFLAGS` other than the fifo reaching make; a default configuration file read by an oracle process or by a compiler under a build; a `Configuration file:` or a wrong `InstalledDir:` in a verdict run's report that is accepted; a `std::process::Command::new` that clippy accepts in a test crate outside `tests/common/`; an expression in a test crate that makes a `Command` of the oracle other than the four methods and does not panic.

Out of the class (written limits): the conductors' and the build linker's identity (L7, L10); a compiler started inside a shell string or copied under another name (L9); each build compile's own report (D3); a test's own flags (L4); `--quick` (L8); runs outside the gate (L6); files changed inside the installation (L1).

## 3. Changes to WP-283 (fix round 2)

Bug class for the brief: **a process that decides a verdict takes its program, arguments, environment or configuration from somewhere nobody built.** The fix is construction, never a longer list. Kiln is mutable: nothing here is to be patched around in Slip; a missing Kiln record is a request (§6). Nothing in Slip reads C++ or decides where a token starts (the lint reads Rust; `prove-clang`'s port reads clang's diagnostic lines).

Order matters; each step has its stop.

**S0. Before anything (after #116 has landed, §7): merge `origin/main`.**

**S1. Prove E1 on the toolchain first.** Add the root `clippy.toml` and a scratch file with the seven forms of §5 `wp283_clippy_refuses_every_spelling`. Run `cargo clippy -p slip_script --all-targets -- -D warnings` (not the full gate).
*Stop* if any form is not reported, or if `xtask/clippy.toml` does not take xtask out of the rule: report which, with clippy's version. Do not add a token pattern to cover it; the design goes back to the coordinator.

**S2. `BuildEnv` and `Jobserver`** (D3) in `xtask/src/corpus/build_env.rs`. `rename.rs`: `Env.makeflags` stays the caller's raw value but is read only by `Jobserver::of_caller`; `build_command` is deleted; `cmake`, every `make`, `patch` and `df` use `BuildEnv::command`. `corpus.rs`: configure and generate use it too; `run_generate`'s line comes from `Jobserver`.
*Stop* if a caller needs a variable that is not in the list: report the variable and the caller; do not add it.

**S3. Build-shape probe and the report's configuration files** (D2.1, D2.2): `ci::parse_clang_config_files(stderr) -> Vec<PathBuf>` (lines that start exactly `Configuration file: `); `Identified::check_run` and `installed_dir_failures` refuse a non-empty result; `build_drivers` runs the build-shape probe per driver after `identify`. Every stand-in that answers `-v` is unchanged (they print no such line); add the line to one stand-in mode per judge for the tests.

**S4. Test crates' constructors** (D5 E2): rewrite `tests/common/oracle.rs`, add `tests/common/proc.rs`; move every caller. PR #116's spawns in `crates/slip_refactor/tests/relocate_render.rs` (`clang`, `compile_object`, `link_objects`, `program_exit`, `nm_objects`) become `Oracle::compile`, `Oracle::link` (also for `-shared`), `proc::built(exe)`, `Oracle::tool(LlvmTool::Nm)`.
*Stop* if a link fails under `-fuse-ld=lld` that linked with the host `ld` (a real difference between the linkers): report the case and both diagnostics; do not add `PATH` to the constructor.
*Stop* if a test needs the oracle's path to *start* something (not as a word of a compile command): report the test.

**S5. `prove-clang.sh` to Rust** (D5 E3). The port keeps every check of the script: the inventory, the entry markers, the `PROOF+B` binding errors, the counts. Mutants in §5.
*Stop* if the script holds a check that cannot be made from clang's exit status and diagnostic lines.

**S6. E1 migration and the lint.** Root and xtask `clippy.toml`; crate-root `allow` in the product crates that spawn (list them in the handback, with the reason each spawns); `Command::new` → `proc::program` / `proc::tool` in the test trees; the `oracle-spawn` lint rewritten to the five rules of D5; the `spawn-census` lint and its file (D7.3). Do this step **last**, straight after a fresh merge of main, because it touches 36 test files; tell the coordinator the moment it is pushed so that other branches are warned (§7).
*Stop* if a test crate needs `std::process::Command::new` itself for what it tests (I found none; `slip_exec`'s tests build `Command` values for the product, which `proc::program` returns).

**S7. Probe cache** (D6) in the corpus_migrate fixtures, and the `Env` seam.

**S8. Specs** (§4), `docs/wp/WP-283.md` "Fix round 2" (per step; mutants with SHA-256 before, mutated, after; variant probes; cost table head against main with both lines per binary), Design 257r §7 (L9 rewritten, L10 added, a pointer to this note).

**S9. Coordinator, after the hosted `check` is green and before the merge** (re-check 1 N-1; not the implementer's): one real `cargo xtask corpus rename llvm … --build` on lib/Support with the constructed environment, and one fresh corpus configure whose `compile_commands.json` is compared byte for byte with the current one.
*Stop* (no merge) if the build fails for a missing variable or the database differs: the missing variable is named and comes back to this design; it is not added ad hoc.

Not in this round, whatever a review suggests: a tool farm for `PATH`; reading the cmake-generated makefiles; any new name list in the lint; caching anything but raw probe outcomes of the real clang; an environment variable that turns any of this off.

## 4. Spec changes (`spec/harness.md`)

**§2, replace the bullet "Each step that runs the oracle identifies it first (WP-283)" up to "`tests/common/oracle.rs`, §6.4, held by the `oracle-spawn` lint, §3)" with:**

> - **Each step that runs the oracle identifies it first (WP-283).** The test binaries of `test` and `kiln` start `clang++-19` only through `tests/common/oracle.rs` (§6.4): no test crate can construct a process outside `tests/common/` (the `clippy` and `kiln` steps refuse `std::process::Command::new` there, §3.2), and the oracle is a value with no path, so the only processes that can be made of it are the four that file makes.

(the rest of the bullet is unchanged.)

**§2, replace limit L9 with:**

> - **L9, the test crates' processes.** What the compiler checks is that a test crate starts a process only through `tests/common/` and starts the oracle only in the constructor's shape (§3.2). It does not see what a process does once started: a test that passes a compiler's name inside a shell command (`proc::tool("sh")` with `-c`), or starts a copy of a compiler under another name, runs it unidentified and in the test's environment. No lint looks for these by name. `Subject`s (`crates/slip_script/tests/header.rs`'s `g++` and other clangs) are not identified. `InstalledDir:` is checked for the four probe commands, not for each test's own flags (L4), and a test's own `-B`, `--ld-path` or `-fuse-ld=` chooses its linker. `xtask`'s own tests start stand-ins and clang as the subjects of the harness they test and are outside the rule.
> - **L10, the build's linker and conductors.** `corpus rename --build` identifies both CMake drivers; `cmake`, `make`, `patch`, the shell, `python3`, the archiver and **the linker** are the first of their names on `PATH` and are not identified. A silent `ld` earlier on `PATH` links anything. The compiles of a build carry no report of their own; their flags are the database's, which Kiln's driver accepted (check 1).

**§3, replace the `oracle-spawn` row and add a row:**

> | `oracle-spawn` | The rule "no test crate constructs a process outside `tests/common/`" (clippy's `disallowed_methods` on `std::process::Command::new`, root `clippy.toml`) cannot be switched off: no attribute under `crates/*/tests/` allows or expects `disallowed_methods`, `clippy::all`, `clippy::style` or `warnings`; the only clippy configuration files are `clippy.toml` (with the entry) and `xtask/clippy.toml`; no script lies in a test tree; `user_config_premise` is used by its one test (§3.2; WP-283, Design 283r). |
> | `spawn-census` | Every file under `xtask/src/`, `crates/*/src/` and `tests/common/` that constructs a `Command` is listed in `xtask/spawn-census.txt` with its count and kind, and the counts are the files' (§3.2). |

**§3.2, replace the `oracle-spawn` item with:**

> - **`oracle-spawn`.** The enforcement is the compiler's, not this lint's: the root `clippy.toml` disallows `std::process::Command::new`, and the gate's `clippy` and `kiln` steps run clippy over every target with warnings denied, so a test crate that names that function by any spelling does not pass. `xtask/` has its own `clippy.toml` without the entry (the harness and its tests start stand-ins and the tools under test). A product crate that starts processes allows the lint at its crate root with a reason; that does not reach its `tests/`. The lint holds what keeps the rule on:
>   1. under `crates/*/tests/`, no attribute holds `allow` or `expect` together with `disallowed_methods`, `clippy :: all`, `clippy :: style` or `warnings`;
>   2. `clippy.toml` at the root holds the entry for `std::process::Command::new`; `xtask/clippy.toml` exists; no other `clippy.toml` or `.clippy.toml` is tracked;
>   3. under `crates/*/tests/` and `tests/common/`, no file has the extension `sh`, `bash`, `zsh` or `pl` or begins with `#!`, but the generators the lint lists by path (`crates/slip_digest/tests/gen/*.py`);
>   4. `user_config_premise` is named only in `config_dirs_refused` of `crates/slip_cli/tests/g1.rs`.
>
>   Messages: `<path>:<line>: oracle-spawn: a test crate may not switch off the process rule (…)`, `<path>: oracle-spawn: a script in a test tree; a test starts processes itself, through tests/common/`, `clippy.toml: oracle-spawn: the entry for std::process::Command::new is missing`. The lint knows no compiler's name.
> - **`spawn-census`.** `xtask/spawn-census.txt`: lines `<path> <count> <kind>`, sorted by path, `<kind>` one of `oracle`, `build`, `subject`, `gate`; `#` starts a comment. `<count>` is the number of token runs `Command :: new` in the file (comments and strings are not tokens). A listed file with another count, a listed file that is gone, and an unlisted file under `xtask/src/`, `crates/*/src/` or `tests/common/` with such a run are violations: `<path>: spawn-census: <n> process constructor(s), the census says <m>`.

**§6.4, in the paragraph "Clang.", replace from "In the test crates, clang is started only through `tests/common/oracle.rs`" to "(`env -i TMPDIR=…`, `--no-default-config`, `-fno-crash-diagnostics`; `prove-clang.sh` of `slip_digest`'s K7 proofs)." with:**

> In the test crates the oracle is a value, `oracle::oracle()`: the first executable `clang++-19` on `PATH` (the one the gate's `test` and `kiln` steps identify, §2) and the directory of its real path. It has no public path but `as_command_word`, the driver's path as a word of a compile command a test writes. It makes four processes and no other: `compile` (absolute program, an environment holding `TMPDIR` only, `--no-default-config` first, then `-fno-crash-diagnostics`), `link` (`compile` and `-fuse-ld=lld`: the linker is the installation's `ld.lld`, since there is no `PATH` to find another), `tool` (an installation tool of the closed list `LlvmTool`, today `llvm-nm`; `TMPDIR` only) and `user_config_premise` (`compile` without `--no-default-config`, for the one premise "clang reads `<dir>/clang++.cfg` under `--config-user-dir=<dir>`", §3.2). Every other process of a test crate comes from `tests/common/proc.rs`: `program` and `tool` (the test's own environment; they refuse, by value, the oracle's driver and any file of its installation directory), `built` (a program the oracle linked: absolute path, `TMPDIR` only), and `oracle::Subject` (another compiler a test examines, found by name, never the oracle: `TMPDIR` only, not identified). No script is run with the oracle: there is none in a test tree (§3.2).

**§6.5, check 4, append to "counts only if that run reports the directory of `realpath(kiln.clangxx)` as `InstalledDir:`":**

> and no `Configuration file:` line (a file a unit's own flags name is read even under `--no-default-config`);

**§6.5, replace check 5 with:**

> 5. with `--build`: before anything is configured, both CMake drivers (`c_compiler` and `cxx_compiler`: the build compiles C files with the C driver whatever the plan judged) are resolved and identified as in check 4, with or without `--accept`, and each is then run once in the build environment itself (`-v -fsyntax-only` on an empty file of its language) and must report the identified `InstalledDir:` and no `Configuration file:`; the patch is applied to a copy of the source directory under the corpus's build directory; the copy is configured and generated as the corpus is (§8.3) and built with clang (`all`). `cmake`, every `make`, `patch` and `df` run in **the build environment**, which is built from nothing and holds exactly: `PATH` (the one the tools were found in; every entry absolute, else the command stops), `TMPDIR` (`rename/build-tmp`, removed afterwards), `PYTHONDONTWRITEBYTECODE=1`, `CLANG_NO_DEFAULT_CONFIG=1` (no compiler the build starts reads a default configuration file) and, when the caller's `MAKEFLAGS` names a jobserver fifo, `MAKEFLAGS=--jobserver-auth=fifo:<path>`: that word and no other. Nothing else of the caller's `MAKEFLAGS` (`n`, `i`, `t`, `k`, `-- VAR=value`, …) and no other variable of the caller's (`GNUMAKEFLAGS`, `MAKEFILES`, `CC`, `CXXFLAGS`, `CPATH`, `CCC_*`, …) reaches the build. The fifo's path must be absolute, name a fifo, and hold no white space, `$`, `\`, `'`, `"` or `#` (make would split it into words), else the command stops (exit 2); without a fifo word there is no `MAKEFLAGS` and `make` runs one job (`no jobserver fifo: make runs one job`). The build succeeds. What this proves and what it does not: §2 L10.

**§6.5, "5 (`build`)" item, replace "with no `-j` (the jobserver in `MAKEFLAGS` bounds them)" with** "with no `-j` (the fifo word of the build environment bounds them)".

**§8.3, add:** "`cmake` and `make` run in the build environment of §6.5 check 5 (`TMPDIR` under the corpus directory), so a corpus and a copy of it are configured in the same environment."

**"Tests", add the names of §5.**

Design 257r §7: L9 as above, L10 added, and one line "Design 283r: the construction of D1 extended to builds and test crates; enforcement moved from the `oracle-spawn` name list to the compiler."

## 5. Tests

Every re-check 1 probe and mutant lands, inverted, as a permanent test without `zz`. Existing `wp283_*` tests stay unless listed as replaced.

| # | Test (file) | Asserts | From |
|---|---|---|---|
| T1 | `wp283_build_makeflags_is_the_fifo_word_only` (`xtask/tests/corpus_rename.rs`) | caller `MAKEFLAGS` = `ni -j2 --jobserver-auth=fifo:<fifo> -- CXX_FLAGS=-no-canonical-prefixes`: the stand-in `make` records exactly `--jobserver-auth=fifo:<fifo>`; caller `n`, `i`, `t`, `k`, `--ignore-errors`, `-- X=1`, each alone: no `MAKEFLAGS` at all, and the step line says one job | re-check 1 WA-1 (`zz_review283r1_build_makeflags_carries_more_than_the_jobserver`), A2 to A6 |
| T2 | `wp283_jobserver_fifo_path_shapes` (unit, `build_env.rs`) | refused with the named error: relative; not a fifo; missing; a blank; a tab; `$`; `\`; a quote; `#`; not UTF-8. Accepted: an absolute fifo. Last `--jobserver-auth=` word wins; `--jobserver-auth=3,4` and `--jobserver-fds=3,4` give `None` | G1 |
| T3 | `wp283_build_env_equals_its_list_under_a_hostile_caller` (`corpus_rename.rs`) | D7.1 for `cmake`, each `make`, `patch`, `df`: the recorded environment equals the map, keys and values, with the hostile file and a made-up name in the caller. Replaces `wp283_build_runs_cmake_and_make_in_an_allowlisted_environment` (which compared keys only) | WA-1 class, `patch`/`df` |
| T4 | `wp283_real_make_and_cmake_under_a_hostile_caller` (new `xtask/tests/build_env.rs`; real cmake, make, clang; projects copied from `283r-fx/proj-ok`, `283r-fx/proj-bad` to `xtask/tests/fixtures/build-env/`) | through `BuildEnv` with every hostile variable set in the caller: the bad project fails at make (exit 2) for each of `MAKEFLAGS` = `n`, `i`, `t`, `--ignore-errors`, `-- CXX_FLAGS=-DINJECTED` and `GNUMAKEFLAGS=n`; the good project builds, its rule environment equals the map plus the closed set (D7.2), no `INJECTED` error; with a test-made fifo of 1 token the build passes and the token is back | A, B, C, F of `283r-fx/build-probes.out` |
| T5 | `wp283_build_probe_refuses_a_configuration_file` (`corpus_rename.rs`, stand-in) and `wp283_clang_no_default_config_is_honoured` (`build_env.rs`, real clang) | stand-in driver printing `Configuration file: /x/clang++.cfg` in the build-shape probe: refused before cmake; control passes. Real: a link to the driver beside `clang++.cfg`, `-no-canonical-prefixes -v`: the line appears without the variable and not through `BuildEnv` | re-check 1 SF-2, P3, P5 |
| T6 | `wp283_accept_refuses_a_run_reporting_a_configuration_file`, `wp283_migrate_refuses_a_run_reporting_a_configuration_file` | a verdict run whose `-v` report has the right `InstalledDir:` and a `Configuration file:` line is refused (exit 0 and exit 1 runs); control | P6 |
| T7 | `wp283_config_file_line_shapes` (unit, `ci.rs`) | zero, one, two lines; indented lookalike not counted; CRLF; a path with a space | the `InstalledDir:` shapes' twin |
| T8 | `wp283_clippy_refuses_every_spelling` (`xtask/tests/lint.rs` or a new `xtask/tests/clippy_spawn.rs`) | a generated crate with no dependencies, the repository's `clippy.toml`, `cargo clippy --offline -- -D warnings`: one `disallowed_methods` error on each marked line and on no other. Lines: `std::process::Command::new("x")`; `use std::process::Command; Command::new`; `use std::process::{self, Command as C}; C::new`; `use std::process as p; p::Command::new`; `type T = std::process::Command; T::new`; `<std::process::Command>::new`; `let f = std::process::Command::new; f("x")`. Not reported: a local `struct Command` with `new`; `std::process::Stdio::null()`; naming the type in a signature | re-check 1 SF-1 (grouped and aliased imports), round 0 SF-3's six evasions |
| T9 | `wp283_oracle_spawn_keeps_the_rule_on` (`xtask/tests/lint.rs`) | flagged: `#![allow(clippy::disallowed_methods)]`, `#[expect(clippy::disallowed_methods, reason = "x")]`, `#![allow(clippy::all)]`, `#[allow(clippy::style)]`, `#![allow(warnings)]`, `#[cfg_attr(test, allow(clippy::disallowed_methods))]` under `crates/a/tests/`; a `crates/a/clippy.toml`; a root `clippy.toml` without the entry; no `xtask/clippy.toml`; `crates/a/tests/x.sh`; an extensionless file starting `#!`. Not flagged: the same attributes in `crates/a/src/lib.rs` and `tests/common/proc.rs`; `#[allow(dead_code)]`; a listed generator | SF-1, N-3, round 0 SF-1 |
| T10 | `wp283_proc_refuses_the_oracle_by_value` (`crates/slip_script/tests/header.rs`) | `should_panic` each: `proc::program(oracle().as_command_word())`; `proc::program("clang++-19")`; `proc::program(<a link to the driver in a scratch directory>)`; `proc::program(<installed>/llvm-nm)`; `find_subject(&["clang++-19"])`. Not refused: `proc::tool("true")`, a missing program, `Oracle::tool(LlvmTool::Nm)` | re-check 1 SF-1's `non_compiler(&clang)`, `non_compiler("clang++-19")`, `subject(&clang)` |
| T11 | `wp283_oracle_processes_have_their_exact_shape` (`header.rs`) | for `compile`, `link`, `tool`, `built`, `Subject::command`: program absolute; `get_envs()` is exactly `TMPDIR` with everything else removed; `get_args()` begin `--no-default-config`, `-fno-crash-diagnostics` (+ `-fuse-ld=lld` for link); under a hostile test environment a stand-in started through `built` sees `TMPDIR` only | D7.1 for the test side |
| T12 | `wp283_link_oracle_ignores_path_ld` (`crates/slip_refactor/tests/relocate_render.rs` or `header.rs`) | a silent `ld` first on `PATH`; a source with an undefined symbol; `Oracle::link` fails (exit 1) | E2, E3 |
| T13 | `k7_partial_*` (existing, now Rust) plus `wp283_k7_proof_judge_rejects` (unit over recorded diagnostics) | a duplicate fixture; a diagnostic outside the inventory; no entry marker; two; a missing binding error under `PROOF+B`; a `fatal error` | port of `prove-clang.sh` |
| T14 | `wp283_spawn_census_matches` (`xtask/tests/lint.rs`) | a fixture tree: count too low, too high, a listed file gone, an unlisted `xtask/src/x.rs` with `Command::new`, `Command::new` in a comment and in a string (not counted) | D7.3 |
| T15 | `wp283_probe_cache_*` (unit, fixtures) | D6 conditions 1, 2, 3, 6: a changed Kiln record with a warm cache still refuses (`wp283_migrate_judge_identity_is_the_gates` runs warm); a stand-in is never cached; a changed file identity misses; `main()`'s `Env` has `None` | Q4 |
| T16 | `wp283_corpus_configure_runs_in_the_build_environment` (`xtask/tests/corpus.rs`) | T3's assertion for corpus preparation's `cmake` and `make` | F3 |

Kept and re-pointed: `lint::wp283_oracle_spawn_flags_the_review_evasions` and `oracle_spawn::tests::*` are replaced by T8 and T9 (their source lines move into T8's crate); `lint::wp283_oracle_spawn_reads_test_scripts` becomes T9's script cases; `lint::wp283_oracle_spawn_holds_the_config_premise_to_its_test` stays.

**Mutants that must die** (isolated; SHA-256 before, mutated, after; killing test named):

| Mutant | Change | Killed by |
|---|---|---|
| M-ENV-VERBATIM | `BuildEnv::new` sets `MAKEFLAGS` to the caller's value | T1, T4 |
| M-ENV-INHERIT | `BuildEnv::command` without `env_clear()` | T3, T4 |
| M-ENV-PATCH | `patch` started with `Command::new` again | T3, T14 |
| M-FIFO-BLANK | the white-space check of `Jobserver::of_caller` removed | T2 |
| M-FIFO-FIRST | first `--jobserver-auth=` word instead of last | T2 |
| M-NOCFG-VAR | `CLANG_NO_DEFAULT_CONFIG` left out of `BuildEnv` | T3, T5 (real) |
| M-CFG-PROBE | the build-shape probe's configuration-file refusal removed | T5 (stand-in) |
| M-CFG-RUN-REN, M-CFG-RUN-MIG | `check_run` ignores configuration files (each judge) | T6 |
| M-CFG-STATUS | configuration files checked on exit 0 only | T6 |
| M-CLIPPY-ENTRY | the entry removed from `clippy.toml` | T8, T9 |
| M-LINT-ATTR | rule 1 of the lint off | T9 |
| M-LINT-SCRIPT | rule 3 off | T9 |
| M-PROC-VALUE | `proc::program`'s refusal removed | T10 |
| M-PROC-DIR | the refusal compares the driver file only, not the directory | T10 (`llvm-nm`) |
| M-ORACLE-ENV | `Oracle::link` without `env_clear()` | T11, T12 |
| M-LINK-LLD | `Oracle::link` without `-fuse-ld=lld` | T11 (T12 fails for the wrong reason without `PATH`; T11 is the pin) |
| M-BUILT-ENV | `proc::built` keeps the test's environment | T11 |
| M-K7-ENTRY, M-K7-BIND | the port accepts a missing entry marker; a missing binding error | T13 |
| M-CENSUS | the census count comparison off | T14 |
| M-CACHE-KEY | the cache key without the file identity | T15 |
| M-CACHE-VERDICT | the cache returns a stored `HostInfo` | T15 |
| re-check 1's eight (R-REN-IGN, R-STATUS-MIG, M-WA1-SUBSET, M-WA2-ENV, O-PRE-RUN, O-CI-INSTDIR, O-DUP-INSTDIR, O-QUICK) | as in the report | still die; M-WA2-ENV now by T3 |

**Variant probes the implementer runs and lists** (class: something of the caller's reaches a verdict process): each variable of the hostile file alone against T4's bad project; `MAKEFLAGS` words `-k`, `-B`, `-o <file>`, `-W <file>`, `--eval=…`, `-f <file>`, `-C <dir>`, `-e` with `CXX=…`; a fifo path that is a symbolic link to a fifo; a `PATH` with a relative entry and with an empty entry; a C-only and a C++-only build (one driver each still identified and probed); `--build` without `--accept`.

## 6. Kiln requests

For kiln-helper, which cannot read Slip's repository. Both are about the product (what Kiln parses), not only the harness. Neither blocks fix round 2.

**KR-283r-1 (extends Kiln WP-4485, compile-command compiler identity; record).**
For a compile command (its `argv`, working directory), without running anything, Slip needs: the real file `argv[0]` names; the installation directory clang itself would report for it as `InstalledDir:`; its LLVM major; whether that installation is the one Kiln selected. The acceptance case is the Debian layout, where the command names a link two levels away from the binary:

```
$ ls -l /usr/bin/clang++-19 /usr/lib/llvm-19/bin/clang++
/usr/bin/clang++-19 -> ../lib/llvm-19/bin/clang++
/usr/lib/llvm-19/bin/clang++ -> clang
$ env -i /usr/bin/clang++-19 -v -fsyntax-only a.cpp 2>&1 | grep InstalledDir
InstalledDir: /usr/lib/llvm-19/bin
$ mkdir farm && ln -s /usr/lib/llvm-19/bin/clang++ farm/clang++
$ env -i farm/clang++ -v -fsyntax-only a.cpp 2>&1 | grep InstalledDir
InstalledDir: /usr/lib/llvm-19/bin          # the link's directory is not the installation
```

Wanted in the record: `driver_real = /usr/lib/llvm-19/bin/clang`, `installed_dir = /usr/lib/llvm-19/bin`, `llvm_major = 19`, `selected = true|false`, and the driver mode the name implies (`clang++` against `clang`). Slip's corpus judges would then compare each clang run's own report with Kiln's record for the same command instead of probing the driver four times; the search list for the command already exists (`kiln_driver::search_list`, WP-4220) and Slip will consume it.

**KR-283r-2 (behaviour; fail closed; small; depends on KR-283r-1).**
A clang 16 or later reads default configuration files before its arguments: `<installed_dir>/<triple>-clang++.cfg`, `<installed_dir>/clang++.cfg` and the like, and the same names in a system and a user directory fixed when that clang was built (`/etc/clang` on Fedora). They hold ordinary flags (`-D`, `-I`, `--sysroot`, `--gcc-triple`). Kiln, given the same compile command, reads none of them and says nothing, so on such a host Kiln parses a different program from the one the codebase's compiler builds. Repro of the clang side (a link is used because nothing may be written under `/usr`; a real host has the file in the installation directory itself):

```
$ printf -- '-DFROM_CFG=1\n' > farm/clang++.cfg
$ printf 'int x = 0;\n#ifdef FROM_CFG\n#error a default configuration file was read\n#endif\n' > a.cpp
$ env -i farm/clang++ -no-canonical-prefixes -v -fsyntax-only a.cpp
InstalledDir: farm
Configuration file: farm/clang++.cfg
a.cpp:3:2: error: a default configuration file was read
$ env -i farm/clang++ --no-default-config -no-canonical-prefixes -fsyntax-only a.cpp; echo $?
0
$ kiln++ --no-default-config -fsyntax-only ok.cpp
kiln++: error: unknown argument: '--no-default-config'
$ kiln++ --config=farm/clang++.cfg -fsyntax-only ok.cpp
kiln++: error: unknown argument: '--config=farm/clang++.cfg'
```

Wanted: (a) when the command's compiler (KR-283r-1) is a clang 16 or later and a default configuration file it would read exists in its installation directory, Kiln either applies it as clang does or refuses the command with a named diagnostic; silence is the defect. The system and user directories are compiled into that clang and cannot be known without running it: say in the record that they were not examined, so Slip can state the limit. (b) Accept `--no-default-config` as "read none" (today a hermetic codebase that passes it is refused whole). (c) `--config=<file>`, `--config <file>`, `--config-user-dir=`, `--config-system-dir=` and `-no-canonical-prefixes` stay refused (they are, today; Slip relies on it: please keep a test), or are honoured exactly. A Kiln main build on this host gave the two `unknown argument` lines above; `-B<dir>` and `-fuse-ld=lld` are accepted.

No request for per-unit search lists or their origins (WP-4218, WP-4219, WP-4220 are in Slip's pin), and none for a linker record (`<llvm_dir>/bin` from the existing record is enough).

## 7. Cost

| Binary | Now (head / main CPU) | After fix round 2 | Rule |
|---|---|---|---|
| `corpus_migrate` | 1.97× (58 tests), 1.69× (main's 50) | ≤ 1.3× on main's 50 with the probe cache (D6); the new tests reported as their own line | over 1.5× like-for-like after the cache: stop and report |
| `corpus_rename` | 1.65× (33 tests), 1.24× (main's 29) | like-for-like stays ≤ 1.3×; new tests (T1, T3, T5, T6) as their own line; no real tools here | over 1.5× like-for-like: stop |
| `build_env` (new) | none | about 5 s CPU absolute (one cmake configure with compiler checks is most of it; share one configured tree per project across T4's cases, since only make's environment varies) | over 10 s: report |
| T8's clippy run | none | 1 to 3 s CPU expected, measured in the handback | over 5 s: move behind the `clippy` step |
| `lint` | 0.22 s | lower (the token analysis is deleted) | none |
| the test crates' binaries | 0.86× to 1.11× | unchanged (constructor swaps); `k7_partial_clang` measured head against main because its script became Rust | over 1.5×: report |
| hosted jobs | no growth | `clippy` and `kiln` steps unchanged (one configuration entry) | none |

Product runs: one more clang process per build driver (the build-shape probe). Follow-up A removes four per driver.

## 8. Ordering with #116 and #94, and follow-ups

1. **#116 (WP-249) lands first** (ruled). Fix round 2 starts by merging main (S0) and moves #116's five spawn helpers onto the constructors in S4. Its `llvm-nm-19` by name becomes `Oracle::tool(LlvmTool::Nm)`; its plain links become `Oracle::link` (lld). If a #116 case links differently under lld, that is S4's stop, raised with WP-249's owner, not patched.
2. **#94 (WP-258)** conflicts with #111 in `fake-cargo.rs`, `ci.rs`, `tests/ci.rs` and `tests/common/mod.rs`, all from fix round 1's `test`-step identification and stand-in changes. Fix round 2 adds nothing to those four files (the only `ci.rs` change is `parse_clang_config_files` and its use, in the oracle section, away from the step code). So: **whichever of #94 and #111 gets its MERGE verdict first lands first, and the other merges main.** #94 is in its fifth fix round and #111 needs this round and a re-check; do not hold either for the other. The conflict resolution is the one fix round 1 recorded for #109 (keep both stand-in branches; the test step still identifies its oracle).
3. **S6 is wide** (36 test files, one line each). It is pushed last, straight after a merge of main. From the moment #111 lands, any branch that adds `Command::new` in a test crate fails `clippy` on its next merge of main, with the reason text naming the fix (`proc::program`). The coordinator tells the in-flight implementers once, at the merge. Stagger the main-merges into branches as usual.
4. **Follow-ups** (packages for the coordinator to number; none is part of fix round 2):
   - **A. Per-run identity against Kiln's per-command record.** `slip_kiln/src/toolchain.rs` uses `kiln_driver::search_list`, `list_origins` and `clang_driver()` (all in the pin) instead of four parses and the `-nobuiltininc` twin; `slip toolchain --json` gains the list for a given command; the judges compare each verdict run's own `-v` list with it and drop the four probes per driver. Closes L4 for judged units, removes the probe cost and the time-of-check gap. Trusted-base adjacent (it changes what the gate compares): Opus review. With KR-283r-1 it also covers the C driver.
   - **B. The build links with the installation's linker** (closes L10's linker): `-DCMAKE_LINKER_TYPE=LLD` in `corpus::cmake_args` for the corpus and the copy alike; acceptance: the corpus's `compile_commands.json` byte-identical before and after, and one real `--build`. Needs a corpus re-configure, so the coordinator schedules it.
   - **C. Exec census** (closes L9 at run time): a gate step that runs the test binaries that link `tests/common/oracle.rs` under `strace -f --seccomp-bpf -e trace=execve,execveat` and checks every executed image against a closed list (the test binary, `slip`, files of the installation started by a test binary with `TMPDIR` only and `--no-default-config`, the linked programs, the named tools). Needs `strace` in the sandbox image and on the hosted runners: the operator's word first. Not validated here (no `strace` on this host).

## 9. Shape-by-shape closure

| Shape | Closed by | Test |
|---|---|---|
| round 0 WA-1: judges accepted another installation or major | fix round 1 (`oracle_identity_failures` for every judge); unchanged; the probe cache may not weaken it (D6.2) | `wp283_judge_refuses_kiln_selecting_another_llvm`, `wp283_migrate_judge_identity_is_the_gates` (run warm, T15) |
| round 0 WA-2: `--build` ran unidentified compilers in the ambient environment | fix round 1 identification; `BuildEnv` (D3); build-shape probe (D2.2) | T3, T4, T5, the three `wp283_build_*` |
| round 0 SF-1: a test script ran `clang++-19` | no scripts in test trees; the oracle is not a path (E2, E3) | T9, T13 |
| re-check 1 WA-1: the caller's whole `MAKEFLAGS` | `MAKEFLAGS` rendered from the fifo path only; nothing verbatim (D3) | T1, T2, T4; M-ENV-VERBATIM |
| re-check 1 SF-1: lint misses `non_compiler`/`subject` arguments, aliased and grouped imports | the claim constructors are gone and the oracle has no path (E2); `Command::new` is refused by the compiler under any import (E1) | T8, T10 |
| re-check 1 SF-2: the build reads `clang++.cfg` files | `CLANG_NO_DEFAULT_CONFIG=1` in `BuildEnv`; build-shape probe; `Configuration file:` refused in every report (D4) | T5, T6, T7 |
| re-check 1 N-3: a script handed the oracle path can run it bare | as round 0 SF-1 | T9, T13 |
| re-check 1 MF-1: #116's raw compile, link, run and `llvm-nm` spawns | `Oracle::compile`, `link`, `tool`, `proc::built` (S4) | T11, T12, #116's own tests |
| re-check 1 SF-3: CI cost | D6 | cost table in the handback |
| re-check 1 N-1: cleared build never run on the real corpus | S9 (coordinator, before the merge) | recorded in `WP-283.md` |
| re-check 1 N-2: per-unit search lists from Kiln | the records exist in the pin; follow-up A | none in this round |
| found here: `patch` and `df` inherit the caller's environment | `BuildEnv` for every conductor | T3; M-ENV-PATCH |
| found here: `GNUMAKEFLAGS`, `MAKEFILES`, `CXXFLAGS` at configure (F1 to F3) | built from nothing | T3, T4 |
| found here: a fifo path with blanks splits into `MAKEFLAGS` words (G1) | path checks of `Jobserver::of_caller` | T2 |
| found here: corpus preparation configures in the ambient environment | `BuildEnv` in `corpus.rs` | T16; S9's database comparison |
| found here: `--config=<file>` in a unit's flags is read under `--no-default-config` (P6) | `Configuration file:` refused per run; Kiln refuses the flag | T6 |
| found here: a silent `ld` on `PATH` links anything (E2) | test crates: `Oracle::link` (lld, no `PATH`); build: **not closed**, limit L10, follow-up B | T12; L10 in the spec |
| found here: Kiln is silent about clang's default configuration files | KR-283r-2 | Kiln's |
