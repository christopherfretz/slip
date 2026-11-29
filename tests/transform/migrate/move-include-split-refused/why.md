09 §5.3 `include_split`: an owned file included at member level of a namespace
block that declares both a stayer and a mover cannot be wrapped (a wrap inside
the included file would close a block opened in another file).
Pre-image: `mixed.inc` declares `inc_stayer` (pinned by S3) and `inc_mover`,
included inside `namespace legacy` in `a.cpp`.
Expected refusal: `refuse(include_split)` at `a.cpp:2:1` pinning `legacy::inc_mover`.
