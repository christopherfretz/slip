# A placement assumption in the second pass ends the run

`migrate run --placement-assumptions --passes 4` ends with status 3 and without
a patch or a summary when a pass after the first still uses a placement
assumption. The map that checks the assumption reads the original text, and not
the image of the pass, so its answer differs from the one in the plan. WP-763.

    ./run.sh <slip> no-loss <work directory, new> [standard] [passes]

All ends below are the same at C++17, C++20 and C++23.

## `no-loss`

No reader is lost. On main (22edb9cdad):

| Passes | Status | End |
| --- | --- | --- |
| 1 | 0 | `refusal_free`, patch published |
| 4 | 3 | `placement evidence changed during planning; rerun on stable inputs` |

## `lost-reader`

Undisturbed, this program ends with status 0 and publishes with one pass and with
four. It fails only if the worker of `b.cpp` dies on both attempts in the second
placement map of the first pass (round 2^62 + 4). That leaves an assumption to the
second pass. `run.sh` does not kill a worker.

| Version | Passes | Status | End |
| --- | --- | --- | --- |
| main (22edb9cdad) | 1, 4 | 3 | `missing or changed placement evidence for <reader> during rediscovery` |
| with WP-758 | 1 | 4 | patch published, `b.cpp` named as lost |
| with WP-758 | 4 | 3 | `placement evidence changed during planning; rerun on stable inputs` |

On main the run stops before the second pass. With WP-758 it gets there and meets
the same end as `no-loss`. The test
`wp758_pass_two_with_an_assumption_ends_the_run` does the kill at C++20.
