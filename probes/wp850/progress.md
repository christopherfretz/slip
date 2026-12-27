# WP-850, progress of the run

State at 2026-12-27T10:47:38Z, 60 minutes after the start; ended, exit code 0.
Slip `86c209a1ad37` with `SLIP_TRIAL_REACH_HOLDS=1`, front end `3c6aabacdcc8`, x86_64, clang++ 19, C++17, level 19, libstdc++ 14.2.0, closed world, engine, destination full, 8 workers.
A judgment without a `jr=` label, or with fewer than 104 readers, is not finished. The tool may delete the shards of old judgments; `judgments.tsv` keeps every one.

```
Plan id: 3be241ec2d39ab573f2b6424d60ee674fbd68b8a67a0e18b31923764b4b24496  (declared plans: 7)
  plan  1: declared=bb23ab0139c3  kept=0
  plan  2: declared=f9ccbea782e4  kept=3
  plan  3: declared=b7cba9f47045  kept=40
  plan  4: declared=569380d8c79b  kept=96
  plan  5: declared=eb0b3ef320f6  kept=97
  plan  6: declared=fcadc133e953  kept=862
  plan  7: declared=c897989721ca  kept=866

Verify rounds (positive acceptance = verified + vbo):
  verify.9223372036854775808 [jr=1 mr=1]: accepted=8/104 (verified=1, vbo=7), rejected=4, not_parsed=92
  verify.9223372036854775809 [jr=2 mr=1]: accepted=18/104 (verified=5, vbo=13), rejected=42, not_parsed=44
  verify.9223372036854775810 [jr=3 mr=2]: accepted=9/104 (verified=1, vbo=8), rejected=22, not_parsed=73
  verify.9223372036854775811 [jr=4 mr=2]: accepted=18/104 (verified=5, vbo=13), rejected=82, not_parsed=4
  verify.9223372036854775812 [jr=5 mr=3]: accepted=9/104 (verified=1, vbo=8), rejected=5, not_parsed=90
  verify.9223372036854775813 [jr=6 mr=3]: accepted=18/104 (verified=5, vbo=13), rejected=13, not_parsed=73
  verify.9223372036854775814 [jr=7 mr=4]: accepted=11/104 (verified=1, vbo=10), rejected=9, not_parsed=84
  verify.9223372036854775815 [jr=8 mr=4]: accepted=20/104 (verified=5, vbo=15), rejected=10, not_parsed=74
  verify.9223372036854775816 [jr=9 mr=5]: accepted=11/104 (verified=1, vbo=10), rejected=9, not_parsed=84
  verify.9223372036854775817 [jr=10 mr=5]: accepted=20/104 (verified=5, vbo=15), rejected=10, not_parsed=74
  verify.9223372036854775818 [jr=11 mr=6]: accepted=101/104 (verified=3, vbo=98), rejected=0, not_parsed=3
  verify.9223372036854775819 [jr=12 mr=6]: accepted=103/104 (verified=5, vbo=98), rejected=0, not_parsed=1
  verify.9223372036854775820 [jr=13 mr=7]: accepted=102/104 (verified=3, vbo=99), rejected=0, not_parsed=2
  verify.9223372036854775821 [jr=14 mr=7]: accepted=104/104 (verified=5, vbo=99), rejected=0, not_parsed=0
```
