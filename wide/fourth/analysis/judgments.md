| Minute | Line of the log |
|---|---|
| 27.0 | fold 1: start: 1242 readers |
| 27.4 | fold 1: done: 1242 readers, 22.9 s, top process 1306 MiB |
| 27.4 | plan, placements: discover: start: 1242 units |
| 31.3 | plan, placements: discover: done: 1242 units, 234.3 s, top process 1306 MiB |
| 31.3 | plan 1: start: 1242 units |
| 42.1 | plan 1: done: 1242 units, 649.1 s, top process 1319 MiB |
| 42.1 | plan 1, read: start: 1242 readers |
| 42.7 | plan 1, read: done: 1242 readers, 37.0 s, top process 3053 MiB |
| 42.7 | reduce 1: start: 1242 readers |
| 43.3 | reduce 1: done: 1242 readers, 36.7 s, top process 4215 MiB |
| 49.9 | fold 2: start: 1242 readers |
| 50.2 | fold 2: done: 1242 readers, 23.3 s, top process 4086 MiB |
| 50.2 | plan, placements: discover: start: 1242 units |
| 54.1 | plan, placements: discover: done: 1242 units, 235.0 s, top process 3968 MiB |
| 54.1 | plan, placements: check: start: 1242 units |
| 56.6 | plan, placements: check: done: 1242 units, 147.7 s, top process 3844 MiB |
| 56.6 | plan 2: start: 1242 units |
| 67.7 | plan 2: done: 1242 units, 665.9 s, top process 3785 MiB |
| 67.7 | plan 2, read: start: 1242 readers |
| 68.3 | plan 2, read: done: 1242 readers, 37.0 s, top process 5547 MiB |
| 68.3 | reduce 2: start: 1242 readers |
| 69.0 | reduce 2: done: 1242 readers, 37.7 s, top process 6032 MiB |
| 69.2 | image 1: start: 175990 edits |
| 76.4 | image 1: done: 175990 edits, 432.3 s, top process 9616 MiB |
| 76.4 | judgment 1: start: 1242 readers |
| 88.6 | judgment 1: done: 1242 readers, 729.0 s, top process 9617 MiB |
| 88.6 | judgment 1, read: start: 1242 readers |
| 89.3 | judgment 1, read: done: 1242 readers, 44.8 s, top process 11078 MiB |
| 89.3 | compiled comparison 1: start: 0 readers |
| 90.1 | compiled comparison 1: done: 0 readers, 46.5 s, top process 9764 MiB |
| 90.1 | list 1: start |
| 90.8 | list 1: done: 7678 items, 40.6 s, top process 9156 MiB |
| 90.8 | publication: start |
| 91.0 | publication: done: 0 files, 13.0 s, top process 6778 MiB |

site-ladders-9223372036854775808.json: map round 2, verify round 9223372036854775808, readers not parsed 1054, refused otherwise 81, cut short 0 (0 of them not among the others), pins 0, openings not written 1
     70255 diagnostic: no member named 'clang' in the global namespace
     24418 diagnostic: only virtual member functions can be marked 'override'
     23196 diagnostic: no matching function for call to 'makeMatcher'
      8814 finding: Changed
      1651 diagnostic: expected namespace name
      1595 diagnostic: expected identifier

stop conflicts
round 2: judged_control {"stop": "budget_exhausted", "forward_stop": "budget", "judgments": 1, "reader_retries": 0, "reuses": 0, "rounds_without_judgment": 0, "last_round_reason": null, "unchanged": 14, "why_stopped": "the judgments that `--judge-rounds` allows are used up; with more the search goes on", "rows_without_place": 4380}
