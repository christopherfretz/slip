# WP-859, progress of the run

State at 2026-12-27T16:53:36Z, 82 minutes after the start; ended, exit code 0.
Slip `1da25103cf07` with `SLIP_TRIAL_REACH_HOLDS=1` and `SLIP_TRIAL_FRIEND_LINES=1`, front end `67e0dfad13bc`, x86_64, clang++ 19, C++17, level 19, libstdc++ 14.2.0, closed world, engine, destination full, 8 workers.
A judgment without a `jr=` label, or with fewer than 104 readers, is not finished. The tool may delete the shards of old judgments; `judgments.tsv` keeps every one.

```
Plan id: 7dbfe9db9b0d7688d45416e253c2f008fdbb3d8e3d6fde0e81192e86276025c0  (declared plans: 13)
  plan  1: declared=cc285c10be6a  kept=0
  plan  2: declared=4650181de598  kept=3
  plan  3: declared=c5e3a1cd79c4  kept=5
  plan  4: declared=66cc8c157b0f  kept=46
  plan  5: declared=1eca996edc53  kept=53
  plan  6: declared=63fe348d1ef0  kept=57
  plan  7: declared=dfd2b3fca877  kept=64
  plan  8: declared=0310139d0965  kept=66
  plan  9: declared=703952dcdf6f  kept=69
  plan 10: declared=bf3e0baf9864  kept=70
  plan 11: declared=6de43bba3f46  kept=72
  plan 12: declared=2c32175271cc  kept=859
  plan 13: declared=46a32259410c  kept=862

Verify rounds (positive acceptance = verified + vbo):
  verify.9223372036854775808 [jr=1 mr=1]: accepted=21/104 (verified=4, vbo=17), rejected=40, not_parsed=43
  verify.9223372036854775809 [jr=2 mr=2]: accepted=21/104 (verified=4, vbo=17), rejected=82, not_parsed=1
  verify.9223372036854775810 [jr=3 mr=3]: accepted=21/104 (verified=4, vbo=17), rejected=33, not_parsed=50
  verify.9223372036854775811 [jr=4 mr=3]: accepted=21/104 (verified=4, vbo=17), rejected=33, not_parsed=50
  verify.9223372036854775812 [jr=5 mr=4]: accepted=19/104 (verified=3, vbo=16), rejected=9, not_parsed=76
  verify.9223372036854775813 [jr=6 mr=4]: accepted=21/104 (verified=4, vbo=17), rejected=9, not_parsed=74
  verify.9223372036854775814 [jr=7 mr=5]: accepted=19/104 (verified=3, vbo=16), rejected=9, not_parsed=76
  verify.9223372036854775815 [jr=8 mr=5]: accepted=21/104 (verified=4, vbo=17), rejected=9, not_parsed=74
  verify.9223372036854775816 [jr=9 mr=6]: accepted=19/104 (verified=3, vbo=16), rejected=8, not_parsed=77
  verify.9223372036854775817 [jr=10 mr=6]: accepted=21/104 (verified=4, vbo=17), rejected=8, not_parsed=75
  verify.9223372036854775818 [jr=11 mr=7]: accepted=19/104 (verified=3, vbo=16), rejected=8, not_parsed=77
  verify.9223372036854775819 [jr=12 mr=7]: accepted=21/104 (verified=4, vbo=17), rejected=8, not_parsed=75
  verify.9223372036854775820 [jr=13 mr=8]: accepted=19/104 (verified=3, vbo=16), rejected=9, not_parsed=76
  verify.9223372036854775821 [jr=14 mr=8]: accepted=21/104 (verified=4, vbo=17), rejected=9, not_parsed=74
  verify.9223372036854775822 [jr=15 mr=9]: accepted=19/104 (verified=3, vbo=16), rejected=9, not_parsed=76
  verify.9223372036854775823 [jr=16 mr=9]: accepted=21/104 (verified=4, vbo=17), rejected=9, not_parsed=74
  verify.9223372036854775824 [jr=17 mr=10]: accepted=19/104 (verified=3, vbo=16), rejected=9, not_parsed=76
  verify.9223372036854775825 [jr=18 mr=10]: accepted=21/104 (verified=4, vbo=17), rejected=9, not_parsed=74
  verify.9223372036854775826 [jr=19 mr=11]: accepted=19/104 (verified=3, vbo=16), rejected=9, not_parsed=76
  verify.9223372036854775827 [jr=20 mr=11]: accepted=21/104 (verified=4, vbo=17), rejected=9, not_parsed=74
  verify.9223372036854775828 [jr=21 mr=12]: accepted=97/104 (verified=4, vbo=93), rejected=6, not_parsed=1
  verify.9223372036854775829 [jr=22 mr=13]: accepted=97/104 (verified=4, vbo=93), rejected=6, not_parsed=1
```
