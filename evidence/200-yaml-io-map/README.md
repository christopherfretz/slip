# YAMLTraits declarator placement readback

The Map trace is based on the exact slice `ee2a10248` and Kiln
`b2f3c93318877aee8810936062fa7416e21bbe7b`. It records the selected
lexical openings and Kiln's original answer without changing any claims.
Use a scratch copy of the complete kept store, with original source
paths available. Build `slip_cli --bin slip` and link `replay.rs`
against that build's `slip_exec` and `slip_model`.

```sh
./replay "$SLIP" "$COPY_OF_STORE" \
  d15887cde2468208b400fed78f2596d378ec5fd14be597ca68c8009e80c53582 \
  "$COPY_OF_STORE/basis.1" \
  89b4493e20bb94b03ad8e73de296f737401ae2a32d593dbc55605862e71ee461 \
  88abb21aad8aad02bf03721f87ab0975509f8694054c3ab7f2eeb6da29e3947d \
  llvm mason "$SCRATCH_SITES" > yaml.out 2> yaml.trace
rg '^yaml-io ' yaml.trace | sort -u
```

`minimal.rs` is a standalone Kiln integration test, run on
`13598a655b5d7abc1960c98545c6b1d99e687794`. Place it in
`crates/kiln_driver/tests` and run `cargo test -p kiln_driver --test minimal
-- --nocapture`. It exercises two plain openings and a third with
its namespace keyword and both braces delivered by `FLOW`. Moving just
the plain openings gives `QualifierUnstable`; including the macro
opening gives `InsideMacroInvocation`. Clang 19 accepts the original
source and the coordinated edit of all three openings, macro argument,
and member declarator. The plain-only edit fails because the retained
specialization still names the moved type and primary template.
