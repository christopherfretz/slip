# Round 8 Image and Verify Findings (C++17 Support Closure)

## Run Configuration

- **Slip commit:** `e4752d5d2c9a7edbd3f517a4ccf91b89975321b3`
- **Kiln pin:** `93c1f65b6392b0d61a0a34985214c20b509a14d5`
- **Target:** `support` closure (398 translation units, `llvm -> mason`)
- **Mode:** ordinary (no judged-control, no site-ladders)
- **Standard / compat level:** C++17, clang compatibility level 19 (`clang++-19`)
- **Command:** `cargo xtask corpus target run support --keep --verify-timeout 3600`
- **Run outcome:** Round 8 reached a refusal-free edit set (3,615 movers, 770 changed files) and entered the publication verification check (`verify.9223372036854775808`), which rejected and froze 19 units. Subsequent rounds (9-13) added pins after freezing those 19 units and reached `max_rounds=12` (`stop_reason=max_rounds`, `plan_state=refused`). Round 11 also ran a second verification pass (`verify.9223372036854775809`), where 397 of 398 units were accepted and only `llvm/unittests/Support/TimerTest.cpp` remained rejected.

## Contents

### 1. `round8.patch`

- Unified diff (4.34 MiB, 770 modified files, paths relative to the LLVM source root) of the round 8 image (3,615 movers).
- **How produced:** Extracted directly from the kept store's round 8 overlay (`overlays/178760542ea3c7cee799cb46f78a539791f84c58c8009d724f9f3022b4f6d7b7.ovly`, dumped with `slip dump <overlay>.ovly`) by diffing each pre-image source file against its post-image blob in `migrate-store/blobs/<post.content>` (`difflib.unified_diff`, 3 lines of context).
- **Identifiers in the store:**
  - `round8` overlay id: `178760542ea3c7cee799cb46f78a539791f84c58c8009d724f9f3022b4f6d7b7`
  - `round8` edit set id: `85c2b747326fc2b58ea9040c8489eeb11d005ed54b0d8d88aa3e03887a68e102`
  - `round8` basis id: `1fa0becd86862bb4e64d3fe97ec435745385991c539ee68994191ed47e4034d8`
  - `round8.patch` sha256: `2d1fa93f32099f82f053281e907df121d7faab4628c9f3707c32ca97cee610cd`
- **Comparison against the C++17 baseline run on `1df633cb5d36` (Kiln `ec5500e907`):**
  - The round 8 `basis_id` (`1fa0becd...`) and mover count (`3615`) match.
  - All 770 file paths and all 770 `(pre.content, post.content)` content hashes in the round 8 overlay (`178760542ea3...`) are identical to the baseline run's final overlay (`035f856cf81c...`). (The raw `edit_set_id` differs because the plan/kiln pin differs, and `round8.patch` uses Python `difflib.unified_diff` formatting whereas the baseline `final.patch` was emitted by `slip apply`.)

### 2. `findings/round8/*.json`, `findings/round11/*.json`, and `findings/index.json`

- One JSON file per gate-refused reader from round 8 (`verify.9223372036854775808`, 19 files) plus `llvm/unittests/Support/TimerTest.cpp` from round 11 (`verify.9223372036854775809`, 1 file), and an index (`findings/index.json`).
- **How produced:** Extracted read-only via `slip dump <shard>` on each observer's verify shard in `migrate-store/shards/<plan>/verify.<round>/<observer>.shard`, keeping the `header`, `outcome`, `counters`, `verdict`, `causes`, `blame`, `attempt_blame`, `one_sided_derived`, `spellings`, `names`, `rebuilt_use`, `ownership`, `binding`, `cmdline_skipped`, and `rule_use` sections, together with the round 8 `publication.rejected` entry from `summary.json`. All source/build path prefixes were stripped to paths relative to the LLVM source root.
- **Note on shard finding list cap:** In-round publication verify shards retain up to 64 listed findings in `sections.verdict.findings` (all `derived_changed` findings appear first; `sections.counters`, `sections.causes.not_waived`, and `publication_rejection` carry full unclipped counts). In three readers (`llvm/lib/IR/Operator.cpp`, `llvm/unittests/Support/Casting.cpp`, and `llvm/unittests/Support/FormatVariadicTest.cpp`), the `recorded_part_differs` finding(s) fall past the 64-entry list cap in `verdict.findings`, while their exact counts and unwaived rule/cause/kind entries appear in `sections.counters` and `sections.causes.not_waived`.
