# Rule M rename projection pin census

The retained SupportTests run of -177 at Slip `2ebb88a21` and
Kiln `6c57c29bc` accepted 1,592 of 3,889 owned units. The count
`macro_block_new_pins_by_cause` in the published
`probes/177-m177g-support-store` archive identifies 25 newly adopted
`rename_projection` keys in round 1 and none later. It lists 9
`mixed_member_invocation` keys in round 1 and 1 in round 2. A key can
appear under more than one cause in this counter. The -206 head archive
`probes/206h-support-store` has the same counts.

The public archive omits the survey shards and blobs, so run this
probe against the original full migrate store. It reads the same
round-zero survey and compares each pin-adopting round's basis digest
to the retained one. It intersects the typed `rename_projection` fold
keys with the keys actually added in the next basis. It then reproduces
the final basis and refolds with those pins removed. The second
variant preserves keys also recorded under another cause in the
pin-adopting rounds.

For the -177 SupportTests archive, the plan is
`dd49981aab7aa736d0b6600a7f6d4623b0ba2e29ae8418de677c8b1971806d3d`,
the last round is 7, and the transform basename is
`760be03d7d69dc8829b64c830992f0d510d07d2d75f11fda5532141fedd2a0fd.trfm`.

```sh
evidence/215-rename-projection/run.sh MIGRATE_STORE PLAN_ID LAST_ROUND TRANSFORM_FILE OUTPUT_DIR
```

Each `result` row reports the variant, removed pins, total movers,
new movers, lost movers, released direct pins, and gained movers
outside the removed pin set. The replay keeps the recorded directive
fallback and the other adopted pins. The result measures the effect
of removing the recorded pins from the final fold. It does not rerun
the edit planner or verify an image. Earlier rounds may have
introduced other holds that a rename-once implementation would
avoid, and a released key could acquire a new hold in the rewritten
image.

Local checks reproduced the retained six-TU Demangle control
(204 movers, 58 stayers, no rename-projection pins). A controlled
`#define DEF namespace legacy { int mover() { return 1; } }` fixture
adopted one rename-projection pin, and both replay variants released
the one owned function.
