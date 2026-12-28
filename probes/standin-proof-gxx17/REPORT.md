# Clang Basic into LLVM with the compiler comparison enabled

## Smoke run

**UNLANDED PROOF BRANCH, PARTS UNREVIEWED**

Slip `e53a61659e2d372b467e7b94ac0325496fdfdfbc`, Kiln
`67e0dfad13bc271bf6a61fa66d3ef76cde30a7f9`. All smoke figures and
accompanying files cover the judged engine on aarch64, g++ 13.3.0 at
gnu++17, clang compatibility level 22, libstdc++ 13, closed world,
destination full.

The inputs are the LLVM 19.1.7 BasicTests tree and database from
[the g++ 13 reference run](https://github.com/christopherfretz/slip/tree/15f4ae08c8427cc42f09acc651fc77a413f97165/probes/standin-gxx17).
The database selects 104 commands. The owned list includes 283 source
paths and 35 generated paths. The policy is `moves clang::PreprocessedEntity`.
The output directory and store are new. The compiler wrapper passes through
the database flags except for the front end's GCC installation selector.
It records invocations with `-S` to check when the comparison runs.

### Outcome

The run exited 0 at `budget_exhausted` after two judgments of plan 1.
It published no patch. All 104 inputs were planned, with no fold error.
The compiler comparison ran in both judgments. The bounded run says
nothing about eventual publication or the tests of a published image.

| Judgment | Decided by the records alone (upper bound) | Accepted with equal undecided rows | Accepted only by the comparison | Held | Wall seconds |
|---|---:|---:|---:|---:|---:|
| 1 | 1 | 7 | 0 | 96 | 372.82 |
| 2 | 5 | 14 | 0 | 85 | 114.46 |

* Judgment 1 accepted 8. Of the 96 refused, 92 had diagnostics and 4
  findings. The first listed initial diagnostic was “expected namespace
  name” in `OpenMPKinds.cpp` at byte 750. The GCC wrapper logged assembly
  invocations for exactly those eight accepted files. Neither file in the
  run's compiler refusal history was among them.
* Judgment 2 accepted 19. Of the 85 refused, 43 had diagnostics, 40
  findings and 2 changed string constants. The first listed initial
  diagnostic was “redefinition of 'TargetOptions'” in Clang's
  `Basic/TargetOptions.h` at byte 814. An additional `ownership_merge`
  issue applied to the run. It did not add another reader.
* GCC compared 21 readers at judgment 2. Each reason in
  [the result](smoke/result.json) occurred once. In `CharInfoTest.cpp`,
  `isDigit('0')` acquired the `::llvm::` prefix. In `DarwinSDKInfoTest.cpp`,
  `VersionTuple(1)` acquired the same prefix. Pairing by order gave one
  pair in the last image and 3,200 named symbols absent from the text.
  Across both images the four refusal counts were zero for
  `unequal_numbers`, `elsewhere`, `undefined` and `type_descriptor`.
  The tool reports pairs only for the last image.

[Positive verify verdicts](smoke/verify.txt) require an OK outcome and
either a verified verdict or a mismatch with no unwaived causes. I
checked the findings of each such reader against the comparison refusals.
After removing those refusals, all mismatch findings were
`derived_indeterminate` with equal pre and post values. The leading
libstdc++ headers accounted for 643 of 1,021 rows in `type_traits`, 171
in `bits/stl_pair.h` and 104 in `tuple` at judgment 1. At judgment 2
the corresponding counts were 2,702, 354 and 637 of 4,421. The verified
count is an upper bound because an incomplete record can appear decided.
[The log](smoke/migrate.log) includes both changed strings and first symbols.

Wall intervals end at the first observation of each round file, within
about one second. The first includes survey and planning. Total wall
time was 488.23 s and CPU time was 1,909.65 s. The comparison took
4.812 s of wall time (0.99%) and 13.51 s of compiler CPU time.

| Through judgment | Coordinator MiB | Largest worker MiB | Largest compiler MiB | Combined compilers MiB | Pool GiB |
|---|---:|---:|---:|---:|---:|
| 1 | 702.20 | 506.45 | 179.73 | 466.53 | 5.41 |
| 2 | 985.86 | 834.59 | 296.79 | 620.91 | 6.23 |

These are peak values from job records for workers, sampled high-water
marks for individual processes and sampled simultaneous RSS for compiler
processes. [Shared pool use](smoke/samples.tsv) was 5.06 GiB when the
first judgment finished. No OOM kills, leftover Slip or compiler processes,
lost slots or excess slots were observed.

### Commands

`ROOT` holds the source and build directories, `WORK` holds the database,
policy and ownership list, and `OUT` is the run directory. `SLIP_BIN` is the release binary and `SCRIPTS` holds the monitor and wrapper. The job runner
supplies the shared jobserver. The monitor starts the indicated command
and records its process ID. It samples process memory each second and pool
use each minute, subtracting inactive file pages. It sends SIGTERM to the
coordinating process on two consecutive samples above 14 GiB or a new
pool OOM kill.

```bash
git submodule update --init kiln
cargo build --release -p slip_cli --bin slip
export SLIP_HARNESS=1 SLIP_REQUAL_CENSUS=1 SLIP_MUT_ADL=none SLIP_TRIAL_REACH_HOLDS=1
mapfile -t OWNED_FLAGS < <(python3 - <<'PY'
import json,os
m=json.load(open(os.environ['WORK']+'/closure-meta.json'))
assert m['root']==os.environ['ROOT']
for rel in m['owned_src_clang']+m['owned_build_clang']:
    print('--owned')
    print(os.path.join(m['root'],rel))
PY
)
test "${#OWNED_FLAGS[@]}" -eq 636
mkdir "$OUT" "$OUT/store"
cp "$SCRIPTS/gcc-wrapper" "$OUT/gcc-wrapper"
tm_build /usr/bin/time -v -o "$OUT/time.log" python3 "$SCRIPTS/watch.py" "$SLIP_BIN" migrate run \
 --db "$WORK/compile_commands.json" --from clang --to llvm \
 --closed-world --placement-assumptions --judged-control --judge-rounds 2 --max-rounds 12 \
 --compiler "/usr/bin/g++-13=$OUT/gcc-wrapper" \
 --policy "$WORK/moves-preprocessed-entity.policy" --relative-to "$ROOT" \
 "${OWNED_FLAGS[@]}" --readonly "$ROOT/src/llvm" --readonly "$ROOT/src/third-party" --readonly "$ROOT/build" \
 --store "$OUT/store" --patch "$OUT/final.patch" --vfs "$OUT/vfs.json" --declared "$OUT/declared" \
 --rounds-dir "$OUT/rounds" --summary "$OUT/summary.json" -j 4 --memory 9G > "$OUT/migrate.log" 2>&1
```

The GCC wrapper was

```bash
#!/bin/bash
args=()
for arg in "$@"; do
    case "$arg" in
        --gcc-install-dir=/usr/lib/gcc/aarch64-linux-gnu/13) continue ;;
        -S) printf '%s %s\n' "$EPOCHREALTIME" "$*" >> "${0%/*}/assembly.log" ;;
    esac
    args+=("$arg")
done
exec /usr/bin/g++-13 "${args[@]}"
```
