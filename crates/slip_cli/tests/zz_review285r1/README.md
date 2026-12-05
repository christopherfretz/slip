zz review-285 re-check 1 (PR #115 head 495307c0a; not for merge).

- `probes/`, `probes2/`: hunt pairs (`pre/m.cpp`, `post/m.cpp`, `flags`), replayed with
  `docs/requests/evidence/wp285-replay.py` (Clang 19.1.7, Kiln main 444a6c6db at 22 and 19,
  Slip at the head); results in `logs/hunt.jsonl`, `logs/hunt2.jsonl`.
- `../verify/zz_review285r1.rs`: the must-not-verify probes as ignored tests, plus running controls.
- `logs/sample-replay.jsonl`: 520 TSV rows replayed (all 144 scoped clang-fallback pins, all 256
  classification pins, 120 random); `scripts/compare.py` -> 0 mismatches.
- `logs/surr256.jsonl`: the 256 classification pins with a compiling surrogate at the same placement
  (`annotate("x")` under the pragma spellings, `deprecated` otherwise); `scripts/surrogate.py check`
  -> 0 mismatches against `changed_groups`.
- `logs/mutants.txt`: mutant runs with SHA-256 before/mutated/restored.
