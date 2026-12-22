# WP-558 reader probe

Run from the checkout with the matching Slip build. Point `STORE` and
`SUMMARY` at a single retained migration run.

```sh
probes-notes/558/read-directives.sh "$STORE" "$SUMMARY" /unittests/Support/KnownBitsTest.h llvm 693 697
```

The arguments after the summary are a header path suffix, the old root,
and the start and exclusive end of the old identifier in the original
file. The probe looks for the one `libslip_model-*.rlib` under
`${CARGO_TARGET_DIR:-target}/release/deps`. Set `SLIP_PROFILE=debug` for a
debug build. To select the exact library directly, set `SLIP_MODEL_RLIB`
to its path in the matching build's `deps` directory. The script links a
temporary executable with rustc. It reads the store and summary without
modifying either or rerunning a parse.

## Reading the output

For each observer with the header in its `map.0` inputs, the probe reads
the directive records in fact kind 21. A second old-root directive in
the same file and scope is a candidate for the positive case. The survey
alone cannot establish its post-image namespace. Missing shards or facts
leave the answer unknown.

Each judgment gives the verify round, worker status, overlay and digest
of the header the reader opened. The retained bytes are under
`store/blobs/<digest>`. The summary gives post-image carets and attributed
pre-image ranges. The diagnostic ID and first opening in translation-unit
order came from a temporary ladder sidecar. That evidence is unavailable
after the run. Offsets in separate files cannot establish lookup order.

A reader without an old opening can pass immediately. A rejection of the
old name in the pair followed by a successful new-only judgment can
coexist with a second directive in the same file and scope. With only a
later opening, the new spelling can parse and still give both a Removed
and an Added finding on that directive. The post-image note can name
the omitted view and the file that opened it. Check these findings even
when the worker status is `Ok`. The judgment decides whether the change
passes.
