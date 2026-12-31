# Turn 7 auxiliary rename refusals

**tool 571ac0082e4d, not yet on main** · Kiln `f207dc27abc4`

Both `TargetOptions` and `Module` returned `not_verified`. In each
45-reader replay, 14 readers were unchanged, 30 passed by outcome
and only `clang/lib/CodeGen/CodeGenAction.cpp` was not accepted.
The spelling checks passed 50 of 50 and 383 of 383 respectively.

## Findings for CodeGenAction.cpp

These counts are per rename. The two saved verification shards have
identical ordered findings and cause records. Joining each finding
index to its assigned cause gives six distinct pairs, so the top ten
includes all of them. The report's cross-reader groups can name a
different first reader for a shared finding.

| Kind | Assigned reason | Findings |
| --- | --- | ---: |
| `derived_indeterminate` | `unaccounted substitution/unaccounted` | 36,258 |
| `derived_indeterminate` | `unaccounted substitution/row-unresolved` | 79 |
| `derived_indeterminate` | `unaccounted substitution/unkeyed` | 2 |
| `indeterminate` | `unaccounted ParamData/flags-default-arg-pending` | 1 |
| `derived_indeterminate` | `unaccounted kiln/spec-row-miss` | 1 |
| `derived_indeterminate` | `unaccounted ParamData/flags-default-arg-pending` | 1 |

All 36,342 findings have equal pre and post hashes. The sole unwaived
group is rule `r3`, reason `unaccounted substitution/row-unresolved`.
The 79 distinct keys are **79 satisfaction, zero other kinds**.
Each has node `substitution` and finding kind `derived_indeterminate`.

## First three findings in stored reader order

Each object below preserves all finding fields and adds the cause
from the separate cause record. Paths are relative to the source root
or the libstdc++ 13 include directory. Empty locations are as stored.

### Finding 1

```json
{
  "kind": "indeterminate",
  "key": "98307a02abedb2e0bcdd912ad6c5e312cf22fa59aad4114026e9830f9992b5eb",
  "file": "llvm/include/llvm/Transforms/Scalar/LoopPassManager.h",
  "pre": "5c80eb3a0fcb052eb4d1b1a87365c299432ba63469eb91e3dff33f3cf6090f1e",
  "post": "5c80eb3a0fcb052eb4d1b1a87365c299432ba63469eb91e3dff33f3cf6090f1e",
  "name": "llvm::createFunctionToLoopPassAdaptor<llvm::PassManager<llvm::Loop, llvm::AnalysisManager<llvm::Loop, llvm::LoopStandardAnalysisResults &>, llvm::LoopStandardAnalysisResults &, llvm::LPMUpdater &>>(llvm::PassManager<llvm::Loop, llvm::AnalysisManager<llvm::Loop, llvm::LoopStandardAnalysisResults &>, llvm::LoopStandardAnalysisResults &, llvm::LPMUpdater &> &&, bool, bool, bool)",
  "where": {
    "pre": {
      "file": "llvm/include/llvm/Transforms/Scalar/LoopPassManager.h",
      "line": 487,
      "column": 1,
      "node": "specialisation",
      "what": "unaccounted ParamData/flags-default-arg-pending"
    },
    "post": {
      "file": "llvm/include/llvm/Transforms/Scalar/LoopPassManager.h",
      "line": 487,
      "column": 1,
      "node": "specialisation",
      "what": "unaccounted ParamData/flags-default-arg-pending"
    }
  },
  "cause": "unaccounted ParamData/flags-default-arg-pending"
}
```

### Finding 2

```json
{
  "kind": "derived_indeterminate",
  "key": "592af5ec7b2e0c1c71a3c3b9c7d10666e44dbcccf7f4a3331a91e2f59a47bf38",
  "file": "",
  "pre": "798363ebb6ea6712d8dd6132d792946fb91d34e3a9b05cb0e401fd9101b1c14a",
  "post": "798363ebb6ea6712d8dd6132d792946fb91d34e3a9b05cb0e401fd9101b1c14a",
  "name": "<substitution unkeyed default_arg>",
  "where": null,
  "cause": "unaccounted substitution/unkeyed"
}
```

### Finding 3

```json
{
  "kind": "derived_indeterminate",
  "key": "e5025d81f7eb51734fbb2c163582498d4f298f667b4919bd159bd8ddb32f5caa",
  "file": "",
  "pre": "798363ebb6ea6712d8dd6132d792946fb91d34e3a9b05cb0e401fd9101b1c14a",
  "post": "798363ebb6ea6712d8dd6132d792946fb91d34e3a9b05cb0e401fd9101b1c14a",
  "name": "<substitution unkeyed alias>",
  "where": null,
  "cause": "unaccounted substitution/unkeyed"
}
```
