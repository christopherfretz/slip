# SupportTests first-round A7 comparison

The A7 switch changed no first-round pin key or class. Both runs used
Slip `21b0e2774`, Kiln `371e4fb03`, 297 observers and placement assumptions.
The control omitted `--placement-paste-products` and stopped after one
round. The two plan IDs differ. Both proposed 2,492 movers before pins.

| First round | A7 off | A7 on |
| --- | ---: | ---: |
| Pin keys in pins-explain.1 | 1,117 | 1,117 |
| Adopted before stop | 0 | 1,117 |
| Witness rows | 3,101 | 3,102 |
| Placement cuts | 2,230 | 2,212 |
| First hazard at gtest-port.h line 830 | 1,704 | 1,704 |
| First hazard at DataTypes.h line 76 | 190 | 190 |

The round cap prevented adoption in the control. All 1,117 keys agree
on their entire class set. Two have one additional witness each with A7
enabled. The new site is AllocatorBase.h byte 3685. Six matching sites
in DenseMap.h and MemAlloc.h have different reader counts. A7 allowed
131 of 131 discovered products in the enabled run.

The placement census has 2,208 common rows after joining observer, main
file, query, file offset, refusal, both verdicts and first unwaived
hazard. Enabling A7 removes 22 rows and adds four. The gtest-port.h
group has 435 edits and 1,269 facts in each arm. This isolates the A7
effect on the first round. The capped control gives no final movement
or later-round comparison. Run-level assumption inventories cover
different numbers of rounds.

## Reproduction

Unpack the stores in `probes/224-a7off-r1-store` at `760a0c3fc`
and `probes/224-support-store` at `61f2154ca` into a7-off and a7-on.
The inputs needed are summary.json, pins-explain.1 and
placement-hazards.1.jsonl. Run `python3 compare.py a7-off a7-on`
to reproduce [the comparison](matched.txt).
