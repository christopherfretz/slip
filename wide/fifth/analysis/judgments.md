| Minute | Line of the log |
|---|---|
| 27.9 | fold 1: start: 1242 readers |
| 28.3 | fold 1: done: 1242 readers, 23.2 s, top process 1285 MiB |
| 28.3 | plan, placements: discover: start: 1242 units |
| 32.4 | plan, placements: discover: done: 1242 units, 242.0 s, top process 1285 MiB |
| 32.4 | plan 1: start: 1242 units |
| 43.6 | plan 1: done: 1242 units, 675.0 s, top process 1308 MiB |
| 43.6 | plan 1, read: start: 1242 readers |
| 44.2 | plan 1, read: done: 1242 readers, 36.5 s, top process 3066 MiB |
| 44.2 | reduce 1: start: 1242 readers |
| 44.9 | reduce 1: done: 1242 readers, 37.2 s, top process 4196 MiB |
| 51.6 | fold 2: start: 1242 readers |
| 52.1 | fold 2: done: 1242 readers, 25.7 s, top process 4122 MiB |
| 52.1 | plan, placements: discover: start: 1242 units |
| 56.1 | plan, placements: discover: done: 1242 units, 241.3 s, top process 3873 MiB |
| 56.1 | plan, placements: check: start: 1242 units |
| 58.7 | plan, placements: check: done: 1242 units, 154.5 s, top process 3813 MiB |
| 58.7 | plan 2: start: 1242 units |
| 70.2 | plan 2: done: 1242 units, 695.1 s, top process 3697 MiB |
| 70.2 | plan 2, read: start: 1242 readers |
| 70.9 | plan 2, read: done: 1242 readers, 37.2 s, top process 5488 MiB |
| 70.9 | reduce 2: start: 1242 readers |
| 71.5 | reduce 2: done: 1242 readers, 38.4 s, top process 5784 MiB |
| 71.8 | image 1: start: 170640 edits |
| 79.2 | image 1: done: 170640 edits, 446.6 s, top process 9504 MiB |
| 79.2 | judgment 1: start: 1242 readers |
| 108.0 | judgment 1: done: 1242 readers, 1725.5 s, top process 9504 MiB |
| 108.0 | judgment 1, read: start: 1242 readers |
| 109.1 | judgment 1, read: done: 1242 readers, 70.8 s, top process 11188 MiB |
| 109.1 | compiled comparison 1: start: 0 readers |
| 109.7 | compiled comparison 1: done: 0 readers, 33.6 s, top process 8965 MiB |
| 109.7 | list 1: start |
| 110.2 | list 1: done: 6723 items, 31.2 s, top process 8514 MiB |
| 110.2 | publication: start |
| 110.5 | publication: done: 0 files, 13.7 s, top process 5555 MiB |

site-ladders-9223372036854775808.json: map round 2, verify round 9223372036854775808, readers not parsed 742, refused otherwise 147, cut short 0 (0 of them not among the others), pins 0, openings not written 1
     34265 finding: Changed
      1438 finding: DerivedIndeterminate
      1037 diagnostic: expected namespace name
       724 finding: DerivedChanged
       704 diagnostic: no member named 'clang' in the global namespace
       414 diagnostic: expected unqualified-id

stop conflicts
round 2: judged_control {"stop": "budget_exhausted", "forward_stop": "budget", "judgments": 1, "reader_retries": 0, "reuses": 0, "rounds_without_judgment": 0, "last_round_reason": null, "unchanged": 14, "why_stopped": "the judgments that `--judge-rounds` allows are used up; with more the search goes on", "rows_without_place": 3861}
