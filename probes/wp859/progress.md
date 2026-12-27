# WP-859, progress of the run

State at 2026-12-27T15:56:54Z, 26 minutes after the start; running.
Slip `1da25103cf07` with `SLIP_TRIAL_REACH_HOLDS=1` and `SLIP_TRIAL_FRIEND_LINES=1`, front end `67e0dfad13bc`, x86_64, clang++ 19, C++17, level 19, libstdc++ 14.2.0, closed world, engine, destination full, 8 workers.
A judgment without a `jr=` label, or with fewer than 104 readers, is not finished. The tool may delete the shards of old judgments; `judgments.tsv` keeps every one.

```
Plan id: 7dbfe9db9b0d7688d45416e253c2f008fdbb3d8e3d6fde0e81192e86276025c0  (declared plans: 3)
  plan  1: declared=cc285c10be6a  kept=0
  plan  2: declared=4650181de598  kept=3
  plan  3: declared=c5e3a1cd79c4  kept=5

Verify rounds (positive acceptance = verified + vbo):
  verify.9223372036854775808 [jr=1 mr=1]: accepted=21/104 (verified=4, vbo=17), rejected=40, not_parsed=43
  verify.9223372036854775809 [jr=2 mr=2]: accepted=21/104 (verified=4, vbo=17), rejected=82, not_parsed=1
  verify.9223372036854775810 [jr=3 mr=3]: accepted=21/104 (verified=4, vbo=17), rejected=33, not_parsed=50
  verify.9223372036854775811 [jr=4 mr=3]: accepted=21/104 (verified=4, vbo=17), rejected=33, not_parsed=50
```
