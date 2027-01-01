| Minute | Line of the log |
|---|---|
| 27.0 | fold 1: start: 1242 readers |
| 27.4 | fold 1: done: 1242 readers, 23.0 s, top process 1304 MiB |
| 27.4 | plan, placements: discover: start: 1242 units |
| 31.1 | plan, placements: discover: done: 1242 units, 223.7 s, top process 1304 MiB |
| 31.1 | plan 1: start: 1242 units |
| 41.6 | plan 1: done: 1242 units, 630.1 s, top process 1317 MiB |
| 41.6 | plan 1, read: start: 1242 readers |
| 42.2 | plan 1, read: done: 1242 readers, 35.6 s, top process 2809 MiB |
| 42.2 | reduce 1: start: 1242 readers |
| 42.8 | reduce 1: done: 1242 readers, 34.7 s, top process 4037 MiB |
| 49.2 | image 1: start: 6036 edits |
| 49.7 | image 1: done: 6036 edits, 30.5 s, top process 7162 MiB |
| 49.7 | judgment 1: start: 1242 readers |
| 95.4 | judgment 1: done: 1242 readers, 2742.3 s, top process 7162 MiB |
| 95.4 | judgment 1, read: start: 1242 readers |
| 98.2 | judgment 1, read: done: 1242 readers, 165.3 s, top process 10059 MiB |
| 98.2 | compiled comparison 1: start: 0 readers |
| 99.1 | compiled comparison 1: done: 0 readers, 55.7 s, top process 8313 MiB |
| 99.1 | list 1: start |
| 99.8 | list 1: done: 230 items, 45.9 s, top process 7563 MiB |
| 99.8 | publication: start |
| 100.0 | publication: done: 0 files, 12.8 s, top process 7052 MiB |

site-ladders-9223372036854775808.json: map round 1, verify round 9223372036854775808, readers not parsed 1, refused otherwise 335, cut short 2 (2 of them not among the others), pins 0, openings not written 0
     89613 finding: Changed
      4303 finding: DerivedIndeterminate
      2566 finding: DerivedChanged
       769 finding: Added
       685 finding: Removed
        40 diagnostic: reference to 'Value' is ambiguous

stop conflicts
round 1: judged_control {"stop": "budget_exhausted", "forward_stop": "budget", "judgments": 1, "reader_retries": 0, "reuses": 0, "rounds_without_judgment": 0, "last_round_reason": null, "unchanged": 14, "why_stopped": "readers without a verdict: 2, and nothing is published while there is one (each has an item); the judgments that `--judge-rounds` allows are used up; with more the search goes on", "readers_without_a_verdict": 2, "holds": null, "rows_without_place": null}
