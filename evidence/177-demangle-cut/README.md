# Rule M Demangle round-one readback

Run against the retained SupportTests store for Slip `6353d92fd` on Kiln
`6c57c29bc`. The trace reports the cut offset, adjacent declarations and
Kiln placement and token results for the three Demangle headers. It keeps
the existing claims and refusal paths.

Build `slip_cli --bin slip` and link `replay.rs` against the same build's
`slip_exec` and `slip_model`. Use a scratch store with the original
corpus paths and resource directory. The runner selects readers using the
original survey input records.

```sh
./replay "$SLIP" "$COPY_OF_STORE" \
  9b765d0d73e82cd0b0abd52280e0a1955e286b83f8a71a96a936ac3aa62782bf \
  "$COPY_OF_STORE/basis.1" \
  760be03d7d69dc8829b64c830992f0d510d07d2d75f11fda5532141fedd2a0fd \
  "$OUT" > "$OUT.stdout" 2> "$OUT.trace"
rg '^demangle-(reader|cut) ' "$OUT.trace"
```
