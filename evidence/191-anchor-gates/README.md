# D-1 dependent anchor gates

This diagnostic overlay of the measured WP-5220 tree logs the first rejecting
gate of a C-post anchor candidate. It leaves Map claims and offers intact.
Reproduce the measurement-only Kiln gitlink from the WP-5220 freeze.

Build `slip` and the one-observer runner against a dedicated Cargo target.
The runner needs the retained round-zero survey shards and source tree.
Use a copied store so the scratch Map round cannot modify the retained run.

```sh
cargo build -p slip_cli --bin slip
deps=target/debug/deps
rustc --edition 2024 -L "dependency=$deps" \
  --extern "slip_exec=$(ls -t "$deps"/libslip_exec-*.rlib | head -1)" \
  --extern "slip_model=$(ls -t "$deps"/libslip_model-*.rlib | head -1)" \
  evidence/191-anchor-gates/replay.rs -o /tmp/d1-anchor-replay
export SLIP_D1_UNNAMED_TRACE=1
plan=959c5146b46a045dd1850768eff3ef96207683e1b03194f606531afd803c15be
transform=89b4493e20bb94b03ad8e73de296f737401ae2a32d593dbc55605862e71ee461
while read -r name observer; do
  /tmp/d1-anchor-replay "$PWD/target/debug/slip" "$store" "$plan" \
    "$store/basis.1" "$transform" "$observer" llvm mason "$out/$name" \
    2> "$out/$name.trace"
done <<'READERS'
APInt f4831b7e6f155f0b0dfa7a484a00fc5429778f3934457ef14934d131d05b78fd
SourceMgr e841e6fab774a525efc366aa9a5b91a7c0af5b5a6630a3e6d4a33c810425d7e4
BinaryStreamReader c6c0993066a6881678ceb2bb6d3af49085c7d01314242c07765baf9a127798b3
Parallel 16fead21fcf59bbcf2209075978e8b6b6783c5824dbe476c1cd9662f6915a0e9
READERS
rg 'd1-unnamed' "$out"
```

These four observers cover all seven ranges in the round-one EDTS report.
APInt covers Hashing.h, STLExtras.h and both bit.h ranges. The other
three observers cover their corresponding range. One observer is enough
to expose its local gate. A global release still needs every reading
observer and the joined physical range to agree.
