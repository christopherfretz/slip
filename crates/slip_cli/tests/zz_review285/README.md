zz probes of the WP-285 review (PR #115 head 484be6a50; not for merge).
- verify/zz_review285.rs: v1-v9 variants the generator does not cross (ignored, must not verify) and the v5 control.
- probes/: the same variants as pre/post/flags dirs, plus kr24ex (KR24's example). scripts/judge.sh runs clang 19 and Kiln main
  fdbce93ed (both levels) independently of wp285-replay.py; sample.py picks the 833-row sample; compare.py rebuilds rows from a
  replay; mutant.py/mutants.sh apply the mutants with SHA-256; cost.sh is the verify CPU pairs.
- logs/: sample-replay.jsonl (833 rows, 0 mismatches), judge-fam.log (all 356 WP-4467/4468 rows, 0 mismatches), mutants.txt,
  ignored-summary.log (2,984 of 2,984 fail as claimed), cost/, zz.log, probes-replay.jsonl.
