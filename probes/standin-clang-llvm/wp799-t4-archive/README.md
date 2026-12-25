# Trial 4 (`run-wp799-trial-4`) Archive

- Tool: `wip/799-trial-4` @ `77a8e1db7eac98c8264ce368b6881225efd258d1` (`kiln` `98e0a8b98a8b115c7a07f5d731f24cf2da24ca2a`, `SCHEME = 15`; merge of `wip/799-trial-3` `71473078fc48` + PR #501 reviewed head `7315ce3382c3`).
- Label: `clang` -> `llvm`, `BasicTests` closure, 104 units, destination FULL, `--judged-control --judge-rounds 40 --max-rounds 12 --closed-world --placement-assumptions`, clang++ 19, C++17, level 19 from DB, libstdc++ 14, `SLIP_HARNESS=1`, `SLIP_MUT_ADL=none`, fresh store.
- Outcome: **PUBLISHED** (`stop_reason=refusal_free`, `judged_control.stop=published`, `plan_state=complete`, `alias_count=0`), `159 / 861` moved (`18.5%`), `54` changed files, `BasicTests 84 listed / 81 passed / 0 failed / 3 skipped`.
- `final.patch`:
  - Raw host patch (before stripping leading corpus root prefix from `---`/`+++` headers): `143811` bytes, sha256 `3f63f0b417fa7b3887e3f81141491f5ab529caf7884cd5c573a4e563cf4abc5e`.
  - Archived path-scrubbed `final.patch` (relative `src/...` / `build/...` headers): `141111` bytes, sha256 `8914dacfab4dbfdfb0dc8130c2712882f46a60867fbdc2336e3caf1368fb98f6`.
