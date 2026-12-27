# Populated-Destination Stand-In Runbook (`clang` -> `llvm` on `BasicTests`, 104 Units)

Reproducible setup, run commands, shard-verdict counting, resource profile, and operational traps for the populated-destination stand-in migration (`--from clang --to llvm`) on LLVM 19.1.7 (`llvmorg-19.1.7`, commit `cd708029e0b2869e80abe31ddb175f7c35361f90`).

---

## 1. Set-Up from a Plain LLVM 19.1.7 Checkout

### 1.1 Why the destination is already full

No pre-migration step is needed to populate the destination namespace. In a standard LLVM + Clang checkout (`-DLLVM_ENABLE_PROJECTS=clang`), `namespace llvm` is already densely populated by 999 read-only LLVM dependency translation units (providing `llvm::swap`, `llvm::hash_value`, `llvm::operator<<`, `llvm::StringRef`, `llvm::SmallVector`, `llvm::Module`, and thousands of types/functions). Migrating `clang` -> `llvm` over the `BasicTests` link closure therefore tests a **full destination** directly on unmodified LLVM 19.1.7 sources.

### 1.2 Directory layout & CMake configuration

Keep both `src/` (plain `llvmorg-19.1.7` checkout) and `build/` under one common root `$ROOT` (required because the migration also rewrites 35 generated `.inc`/`.h` files under `$ROOT/build/tools/clang/`):

```bash
export ROOT=/path/to/standin-clang-basic
export WORK=/path/to/standin-work
export LOGS="$WORK/setup-logs"
mkdir -p "$ROOT" "$LOGS"

# Copy or hardlink your plain llvmorg-19.1.7 source tree to "$ROOT/src"
# (Use a real copy if you will ever patch $ROOT in place; never mutate a shared corpus src.)
cp -al /path/to/llvm-19.1.7-src "$ROOT/src"

cmake -S "$ROOT/src/llvm" -B "$ROOT/build" \
  -G "Unix Makefiles" \
  -DCMAKE_BUILD_TYPE=Release \
  -DCMAKE_CXX_STANDARD=17 \
  -DCMAKE_C_COMPILER=clang-19 \
  -DCMAKE_CXX_COMPILER=clang++-19 \
  -DCMAKE_EXPORT_COMPILE_COMMANDS=ON \
  -DLLVM_ENABLE_PROJECTS=clang \
  -DLLVM_TARGETS_TO_BUILD="X86;AArch64" \
  -DLLVM_INCLUDE_TESTS=ON \
  -DLLVM_INCLUDE_BENCHMARKS=OFF \
  -DLLVM_INCLUDE_EXAMPLES=OFF \
  -DLLVM_ENABLE_ZLIB=OFF \
  -DLLVM_ENABLE_ZSTD=OFF \
  -DLLVM_ENABLE_LIBXML2=OFF \
  -DLLVM_ENABLE_LIBEDIT=OFF \
  -DLLVM_ENABLE_LIBPFM=OFF \
  > "$LOGS/cmake.log" 2>&1
```

Key properties of the resulting compilation database:
- Standard / toolchain: `C++17`, `clang++-19` (clang compat level 19), `libstdc++ 14` (Debian 13 / trixie), `Release`.
- Zero PCH/module flags (`grep -cE 'fmodule|include-pch|\.pcm|\.gch|bmi-image' "$WORK/compile_commands.json"` must be `0`).

### 1.3 Target to build before any unit can parse

Build `BasicTests` (and keep the full `make` log — it is used to select the exact 104 units):

```bash
# Omit -j if inheriting a jobserver via MAKEFLAGS; on a standalone 8-CPU box pass -j 8 (or -j 4).
/usr/bin/time -v make -C "$ROOT/build" --output-sync=target BasicTests \
  > "$LOGS/make-BasicTests.log" 2>&1
```

This single target builds:
- Host generators (`llvm-tblgen`, `clang-tblgen`),
- All required generated LLVM headers under `$ROOT/build/include/llvm/` (read-only) and all **35 generated Clang headers** under `$ROOT/build/tools/clang/` (`AttrHasAttributeImpl.inc`, `AttrSubMatchRulesList.inc`, `Builtins*.inc`, `Diagnostic*Kinds.inc`, `DiagnosticGroups.inc`, `RegularKeywordAttrInfo.inc`, `Version.inc`, `arm_*.inc`, `riscv_*.inc`, `Config/config.h`, `Sema/AttrParsedAttr*.inc`, `Sema/AttrSpellingListIndex.inc`, `lib/Basic/VCSVersion.inc`),
- The libraries (`libclangSupport.a`, `libclangBasic.a`, `libclangLex.a`, and LLVM static libs) and the reference binary `$ROOT/build/tools/clang/unittests/Basic/BasicTests`.

Record the unmoved test baseline:

```bash
BIN="$ROOT/build/tools/clang/unittests/Basic/BasicTests"
"$BIN" --gtest_list_tests > "$LOGS/ref-list.txt" 2>&1
"$BIN" > "$LOGS/ref-run.txt" 2>&1
```

Expected unmoved reference result: **84 tests listed, 81 passed, 0 failed, 3 skipped** (`SarifTest.cpp:130, 151, 170` death tests skipped in Release builds).

### 1.4 Selecting the 104 units and 318 owned files

1. **104 units (`$WORK/compile_commands.json`):**
   - Scan `$LOGS/make-BasicTests.log` for every `Building (?:CXX|C) object (\S+)` line and match each object path against the `"output"` field of `$ROOT/build/compile_commands.json` (`1,124` compiled objects total).
   - Partition the `1,124` entries:
     - `999` non-Clang entries (`src/llvm/` and `src/third-party/`) -> LLVM/gtest dependencies (not in Slip's DB).
     - `21` host-tool entries matching `"clang-tblgen" in output or "/utils/TableGen/" in file` -> **excluded**.
     - **`104` Clang closure units** (`"/src/clang/" in file`, excluding `clang-tblgen`):
       - `43` `clang/lib/Basic`
       - `28` `clang/lib/Basic/Targets`
       - `23` `clang/lib/Lex`
       - `1` `clang/lib/Support` (`RISCVVIntrinsicUtils.cpp`)
       - `9` `clang/unittests/Basic`
   - Write those 104 entries to `$WORK/compile_commands.json`.

2. **318 owned files (`owned_src_clang` + `owned_build_clang`):**
   - For each of the 104 entries, strip `-c`, `-o <arg>`, `-MD`, `-MMD`, `-MP`, `-MF <arg>`, `-MT <arg>`, `-MQ <arg>`, append `-M`, run it in `entry["directory"]`, normalize every dependency path relative to `$ROOT`, and collect:
     - Every touched path under `src/clang/` (**283 files**),
     - Every touched path under `build/tools/clang/` (**35 generated files**).
   - Sanity check: running `-M` on the 999 LLVM dependency units confirms **0** of them read any file under `src/clang/` or `build/tools/clang/`.
   - The exact 318 relative paths are archived in this branch at `probes/standin-clang-llvm/wp799-t1-archive/closure-meta.json` (`owned_src_clang` and `owned_build_clang`).

Minimal Python snippet to generate `$WORK/compile_commands.json` and `$WORK/closure-meta.json` from `$ROOT` and `$LOGS/make-BasicTests.log`:

```python
import concurrent.futures, json, os, re, shlex, subprocess

root = os.path.realpath(os.environ["ROOT"])
work = os.path.realpath(os.environ["WORK"])
logs = os.path.realpath(os.environ["LOGS"])

full_cdb = json.load(open(os.path.join(root, "build", "compile_commands.json")))
by_obj = {e["output"]: e for e in full_cdb if e.get("output")}

objs, seen = [], set()
pat = re.compile(r"Building (?:CXX|C) object (\S+)")
for line in open(os.path.join(logs, "make-BasicTests.log"), errors="replace"):
    m = pat.search(line)
    if m and m.group(1) not in seen:
        seen.add(m.group(1))
        objs.append(m.group(1))

clang_units = [
    by_obj[o] for o in objs
    if o in by_obj
    and "/src/clang/" in by_obj[o]["file"]
    and "clang-tblgen" not in by_obj[o].get("output", "")
    and "/utils/TableGen/" not in by_obj[o]["file"]
]
assert len(clang_units) == 104, len(clang_units)

def deps_of(entry):
    argv = list(entry["arguments"]) if "arguments" in entry else shlex.split(entry["command"])
    out, skip = [], False
    for a in argv:
        if skip:
            skip = False; continue
        if a in ("-o", "-MF", "-MT", "-MQ"):
            skip = True; continue
        if a in ("-c", "-MD", "-MMD", "-MP"):
            continue
        out.append(a)
    out.append("-M")
    p = subprocess.run(out, cwd=entry["directory"], capture_output=True, text=True, check=True)
    text = p.stdout.replace("\\\n", " ").split(":", 1)[-1]
    pref = root + "/"
    return {
        ap[len(pref):]
        for tok in text.split()
        for ap in (os.path.normpath(os.path.join(entry["directory"], tok)),)
        if ap.startswith(pref)
    }

owned_src, owned_build = set(), set()
with concurrent.futures.ThreadPoolExecutor(max_workers=8) as ex:
    for deps in ex.map(deps_of, clang_units):
        for rel in deps:
            if rel.startswith("src/clang/"):
                owned_src.add(rel)
            elif rel.startswith("build/tools/clang/"):
                owned_build.add(rel)

assert len(owned_src) == 283 and len(owned_build) == 35, (len(owned_src), len(owned_build))
json.dump(clang_units, open(os.path.join(work, "compile_commands.json"), "w"), indent=2)
json.dump({
    "root": root,
    "clang_units": len(clang_units),
    "owned_src_clang": sorted(owned_src),
    "owned_build_clang": sorted(owned_build),
}, open(os.path.join(work, "closure-meta.json"), "w"), indent=2)
```

### 1.5 Policy file (`moves-preprocessed-entity.policy`)

Create `$WORK/moves-preprocessed-entity.policy` (archived verbatim at `probes/standin-clang-llvm/wp799-t1-archive/moves-preprocessed-entity.policy`):

```text
moves clang::PreprocessedEntity
```

**Why this 1-line policy is required:** Without it, a single pre-judgment `S2` seed — `clang::PreprocessedEntity` in `src/clang/include/clang/Lex/PreprocessingRecord.h` (`member[virtual=0,used=2,incomplete=0]` via `operator new` / `operator delete`) — propagates through `S7` friend chains before judgment 1 and holds **27 core Clang classes** (`PreprocessingRecord`, `ASTReader`/`ASTWriter`, `DiagnosticsEngine`, `FileID`, `Preprocessor`, `SourceLocation`, `SourceManager`, `OpenCLOptions`, `Lexer`, `Diagnostic`, `Selector`, ...) plus 6 `adl_reach_lost` entities (see `stay_explain_1.tsv`). Adding `moves clang::PreprocessedEntity` overrides that single `S2` seed so the core Clang classes participate in plan 1 (`772` owned movers in F6–F7c; `861` owned once local declarations are counted in Trial 3/4).

---

## 2. Exact Run Commands & Positive Acceptance Counting

### 2.1 Building the tool

```bash
cargo build --release -p slip_cli --bin slip
```

### 2.2 Exact `slip migrate run` command

Always use a **fresh `--store` directory** for every tool commit (never share a store across commits or digest schemes).

```bash
export SLIP_HARNESS=1
export SLIP_REQUAL_CENSUS=1
export SLIP_MUT_ADL=none   # used on joint F7c and Trials 1-4; omit only if testing mutable ADL

# Build --owned flags from closure-meta.json (all 318 paths under $ROOT):
mapfile -t OWNED_FLAGS < <(
  python3 -c '
import json, os, sys
m = json.load(open(sys.argv[1]))
r = m["root"]
for rel in m["owned_src_clang"] + m["owned_build_clang"]:
    print("--owned")
    print(os.path.join(r, rel))
' "$WORK/closure-meta.json"
)

mkdir -p "$OUT"
/usr/bin/time -v "$SLIP_BIN" migrate run \
  --db "$WORK/compile_commands.json" \
  --from clang --to llvm \
  --closed-world \
  --placement-assumptions \
  --judged-control \
  --judge-rounds 40 \
  --max-rounds 12 \
  --policy "$WORK/moves-preprocessed-entity.policy" \
  --relative-to "$ROOT" \
  "${OWNED_FLAGS[@]}" \
  --readonly "$ROOT/src/llvm" \
  --readonly "$ROOT/src/third-party" \
  --readonly "$ROOT/build" \
  --store "$OUT/store" \
  --patch "$OUT/final.patch" \
  --vfs "$OUT/vfs.json" \
  --declared "$OUT/declared" \
  --rounds-dir "$OUT/rounds" \
  --summary "$OUT/summary.json" \
  > "$OUT/migrate.log" 2>&1
```

Notes:
- **Concurrency flag:** On a shared jobserver host, inherit `MAKEFLAGS` + `TM_JOBS_CHANNEL=fifo` and pass **no** `-j`. On a standalone 8-CPU / 16 GiB machine, pass `-j 4` (see Section 3 for memory sizing).
- **Precedence of `--owned` vs `--readonly`:** The 35 explicit `--owned` files under `$ROOT/build/tools/clang/` override `--readonly "$ROOT/build"`, leaving `$ROOT/build/include/llvm/` read-only while permitting Clang's 35 generated headers to be edited.
- **Trial branches with a second-judge rows dump:** Trial tools (`wip/799-trial*`) additionally accept `--trial-rows "$OUT/trial-rows.txt"` (omit on standard `main` builds).

### 2.3 Counting "accepted of 104 at plan N" (positive verdict count)

A reader is **accepted** at a judgment if and only if its verify shard has:
- `sections.outcome.status == "ok"`, AND
- EITHER `sections.verdict.kind == "verified"`,
- OR (`sections.verdict.kind == "mismatch"` AND `sections.causes.not_waived` is empty) — counted as `verified_by_outcome` (`vbo`).

Otherwise:
- `sections.outcome.status != "ok"` -> `not_parsed`
- `sections.outcome.status == "ok"` and neither accepted branch above -> `rejected` (covers `mismatch` with non-empty `causes.not_waived`, `unverified`, etc.).

Use the standalone script beside this runbook (`probes/standin-clang-llvm/count_accepted.py`):

```bash
python3 probes/standin-clang-llvm/count_accepted.py \
  --slip "$SLIP_BIN" \
  --store "$OUT/store" \
  --rounds-dir "$OUT/rounds"
```

To inspect a single verify round while a run is still in progress:

```bash
python3 probes/standin-clang-llvm/count_accepted.py \
  --slip "$SLIP_BIN" \
  --store "$OUT/store" \
  --verify-round 9223372036854775815
```

`count_accepted.py` invokes `SLIP_HARNESS=1 <slip> dump` on each shard under `$OUT/store/shards/<plan_id>/verify.<vr>/*` (and on `$OUT/store/declared/*.decl` to list each plan's hash and `kept` count) and prints `verified`, `vbo`, `accepted (= verified + vbo)`, `rejected`, and `not_parsed` for every completed judgment.

### 2.4 Whole-tree compile, link, and `BasicTests` proof of a published patch

1. Copy `$ROOT` to a scratch directory `$PROOF` (**real copy for edited files**, do not patch through hardlinks into `$ROOT/src`):
   ```bash
   mkdir -p "$PROOF"
   cp -a "$ROOT/src" "$PROOF/src"
   cp -a "$ROOT/build" "$PROOF/build"
   ```
2. Apply `$OUT/final.patch` (if headers are rooted at `$ROOT`, adjust with `-p` or rewrite the `$ROOT/` prefix to `$PROOF/` before `patch -p0`).
3. Recompile all 104 units from `$WORK/compile_commands.json` after substituting `$ROOT` -> `$PROOF` in `directory`, `file`, and `command`/`arguments` (preserving the exact `clang++-19` flags).
4. Re-archive `libclangSupport.a`, `libclangBasic.a`, `libclangLex.a`, relink `tools/clang/unittests/Basic/BasicTests` (e.g. via `make -C "$PROOF/build" BasicTests` or the exact link command from `link.txt`), and run `$PROOF/build/tools/clang/unittests/Basic/BasicTests`.
5. Compare against the unmoved baseline: **84 listed / 81 passed / 0 failed / 3 skipped**.

---

## 3. Resource Cost & Fit on an 8-CPU / 16 GiB (12 GiB Usable) / 200 GiB Host

### 3.1 Measured cost on a 64-core / 251 GiB x86_64 host (shared 64-token job pool)

| Workload | Judgments / Plans | Wall time | Total CPU (`user + sys`) | Avg active cores | Coordinator peak RSS | Largest single worker RSS | Disk (`store` + `rounds` + `summary.json`) |
|---|---:|---:|---:|---:|---:|---:|---:|
| Setup (`src` + `build` via `make BasicTests`, 1,124 objs) | — | — | — | — | — | — | ~`5–6 GiB` standalone (`2.6 GiB` `build/` + `~3 GiB` LLVM 19.1.7 `src/`) |
| Short run (F7b, stop at `jr=8`) | 8 / 3 | `17m 10s` | `18,278 s` (`5.1 CPU-h`) | `17.8` | `1.41 GiB` (`1,479,240 KB`) | `~3.2 GiB` (plan/verify) | `1.7 GiB` |
| Medium run (Joint F7c, stop at `jr=14`) | 14 / 6 | `34m 41s` | — | — | `1.55 GiB` (`1,626,496 KB`) | `~3.2 GiB` | `2.5 GiB` |
| Long run (Trial 4, published at `jr=35`) | 35 / 16 | `1h 31m 06s` | `83,869 s` (`23.3 CPU-h`) | `15.3` | `4.67 GiB` (`4,944,568,320 B`) | Survey `677 MiB` (`710 MB`); Plan/verify `3.19 GiB` (`3,425,837,056 B`) | `5.8 GiB` (incl. `663 MiB` `summary.json`) |
| Long run (Trial 3, `gate_rejected` at `jr=35`) | 35 / 16 | `1h 46m 15s` | `85,235 s` (`23.7 CPU-h`) | `13.4` | `4.59 GiB` (`4,812,960 KB`) | `3.19 GiB` | `5.8 GiB` |

Worker RSS distribution from Trial 4 `summary.json` `phases`:
- `survey`: `peak_rss_max = 677 MiB`, `peak_rss_sum = 12.35 GiB` across 104 units (~`121 MiB` mean per TU).
- `plan` / `verify`: `peak_rss_max = 3.19 GiB` (heaviest single TUs such as `DiagnosticIDs.cpp` / `Preprocessor.cpp` / target files), `peak_rss_sum = 16.57 GiB` (~`163 MiB` mean per TU).
- Coordinator peak RSS grows roughly linearly with the number of plans/judgments held in memory: `~1.4–1.6 GiB` at 8–14 judgments, reaching `~4.6–4.7 GiB` at 35 judgments / 16 plans.

### 3.2 Fit estimate for 8 CPUs, 12 GiB RAM budget, 200 GiB disk

- **Disk (200 GiB): Easily fits.** Plain LLVM 19.1.7 checkout + `BasicTests` build takes ~`5–6 GiB`; one run store + `rounds/` + `summary.json` takes `1.7–5.8 GiB`; a proof copy adds `~5–6 GiB`. Clean up old run stores once archived.
- **Wall time (8 CPUs):** Expect ~`2x` the 15–18 effective-core wall times above: **`~35–45 min`** for an 8–14 judgment run, **`~2.5–3.5 hours`** for a 35-judgment run (`23.3 CPU-h / 8 ≈ 2.9 h` CPU floor).
- **Memory (12 GiB budget) with `-j 8`: Tight/risky on long runs; use `-j 4` for safety.**
  - At **8–14 judgments** (coordinator `~1.5 GiB`): `-j 8` typically sits around `5–8 GiB` total, spiking to `~8–10 GiB` if two heavy TUs peak together — usually fits in 12 GiB, with modest headroom.
  - At **35 judgments** (coordinator `~4.7 GiB`): `-j 8` with one `3.2 GiB` heavy TU + 7 other workers (`0.3–0.8 GiB` each) reaches **`~10–13 GiB`** and risks OOM on a 12 GiB no-swap container.
  - **Recommendation:** Run with **`-j 4`** on a 12 GiB / 0-swap box (coordinator `4.7 GiB` + 1 heavy worker `3.2 GiB` + 3 workers `~1.5 GiB` ≈ `9.4 GiB` worst case), or `-j 6` only for short runs (`<= 14` judgments) while watching RSS.

---

## 4. Traps That Bit Us

1. **Counting "accepted" as `104 - rejected` instead of positive shard verdicts.**
   A reader with derived rows can end `unverified` with no finding row; subtracting `rejected` from `104` silently counted those as accepted and inflated the figure. Always count positively from the verify shards (`outcome.status == "ok"` and either `verdict.kind == "verified"` or `verdict.kind == "mismatch"` with `causes.not_waived` empty) using `count_accepted.py`.

2. **Forgetting to exclude `clang-tblgen` or forgetting to include the 35 generated `build/tools/clang/` headers in `--owned`.**
   - `make BasicTests` compiles 21 `clang-tblgen` units under `src/clang/utils/TableGen/`. They are host build tools, not part of `BasicTests`, and must be excluded from the 104-unit database.
   - The 35 generated `.inc`/`.h` files under `build/tools/clang/` contain `namespace clang` / `clang::` code included by the 104 units. All 35 must be passed via `--owned` (beside `--readonly "$ROOT/build"`), and any post-image patch/build/section-compare proof must operate on a copy rooted at the **common `$ROOT` containing both `src/` and `build/`**, never `src/` alone.

3. **Omitting `moves-preprocessed-entity.policy` or reusing an old `--store` across tool commits.**
   - Without `moves clang::PreprocessedEntity`, one `S2` seed (`PreprocessedEntity` `operator new`/`delete`) holds 27 core Clang classes via `S7` friend chains from round 0, changing the baseline completely.
   - Never reuse `--store` across different tool commits or digest schemes (`SCHEME` bumps refuse or invalidate prior stores). Always point `--store` at a fresh directory.

4. **Unsafe run cancellation, hardlinked proof trees, and `clang::Module` in `--had` section checks.**
   - Never `SIGKILL` (`kill -9`) `slip migrate run`: it leaks jobserver tokens and leaves parent-1 worker orphans. Record the coordinator PID, inspect its process tree, send `SIGTERM`, and verify zero remaining `slip` processes (including `ppid == 1`) and zero lost jobserver tokens.
   - If `$ROOT/src` was created with `cp -al` from a shared LLVM checkout, never apply a patch in place; copy to a real scratch tree (`cp -a`) for build/test proofs.
   - When verifying an image with `probes/wp796-sections/compare_units.py --had had.txt`, `Module.cpp` is flagged because `clang::Module` -> `llvm::Module` matches LLVM's pre-existing `llvm::Module` symbol in the unmoved build's `had.txt` — expected on a full destination, not a miscompile.
