# Eighth pass: a version made while the run goes on

Tool main 76c23ccd5dbb reviewed + front end 3ff0b5617254 (under review there, its PR head; as it is). 1,242 units, 18 hand edits,
up to three judgments. The run began at 19:30 UTC and is stopped at 22:00 UTC at the latest. This is 21:01 UTC. Nothing here is a result yet.

The array program of the seventh pass is read the same both ways now: yes (`small-array-type/README.md`).

- judgment 1: 1134 of 1,242 readers done; ok 1134
- peaks so far: top process 10.8 GiB, all processes 55.9 GiB; most workers in the last sample 45

| UTC | Step | |
|---|---|---|
| 19:30:26 | steps file | start |
| 19:30:26 | steps file | done: 18 lines, 0.0 s, top process 9 MiB |
| 19:30:26 | store | start |
| 19:30:26 | store | done: 0.0 s, top process 9 MiB |
| 19:30:26 | database | start |
| 19:30:27 | database | done: 1242 entries, 0.7 s, top process 26 MiB |
| 19:30:27 | compilers | start: 1242 commands |
| 19:30:27 | compilers | done: 1242 commands, 0.9 s, top process 27 MiB |
| 19:30:27 | survey | start: 1242 units |
| 19:41:13 | survey | done: 1242 units, 645.2 s, top process 34 MiB |
| 19:41:13 | survey, read | start: 1242 readers |
| 19:42:09 | survey, read | done: 1242 readers, 56.0 s, top process 647 MiB |
| 19:42:09 | survey, placements: discover | start: 1242 units |
| 19:45:01 | survey, placements: discover | done: 1242 units, 172.0 s, top process 958 MiB |
| 19:45:01 | survey, placements: check | start: 1242 units |
| 19:47:56 | survey, placements: check | done: 1242 units, 175.5 s, top process 1054 MiB |
| 19:47:56 | survey, placements: rediscover | start: 176 units |
| 19:48:23 | survey, placements: rediscover | done: 176 units, 27.1 s, top process 1062 MiB |
| 19:48:23 | survey, with placements | start: 1242 units |
| 19:57:39 | survey, with placements | done: 1242 units, 555.5 s, top process 1066 MiB |
| 19:57:39 | fold 1 | start: 1242 readers |
| 19:58:02 | fold 1 | done: 1242 readers, 23.5 s, top process 1307 MiB |
| 19:58:02 | plan, placements: discover | start: 1242 units |
| 20:01:50 | plan, placements: discover | done: 1242 units, 228.2 s, top process 1307 MiB |
| 20:01:50 | plan 1 | start: 1242 units |
| 20:12:37 | plan 1 | done: 1242 units, 646.4 s, top process 1329 MiB |
| 20:12:37 | plan 1, read | start: 1242 readers |
| 20:13:12 | plan 1, read | done: 1242 readers, 35.6 s, top process 2744 MiB |
| 20:13:12 | reduce 1 | start: 1242 readers |
| 20:13:47 | reduce 1 | done: 1242 readers, 34.8 s, top process 3946 MiB |
| 20:13:47 | plain map | start: 1242 units |
| 20:20:20 | plain map | done: 1242 units, 392.6 s, top process 3759 MiB |
| 20:20:20 | plain map, read 1 | start: 1242 readers |
| 20:20:22 | plain map, read 1 | done: 1242 readers, 2.4 s, top process 3934 MiB |
| 20:20:22 | image 1 | start: 6036 edits |
| 20:20:52 | image 1 | done: 6036 edits, 30.3 s, top process 6991 MiB |
| 20:20:52 | judgment 1 | start: 1242 readers |
