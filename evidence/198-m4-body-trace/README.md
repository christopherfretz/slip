# BitmaskEnum round-one Map replay

This diagnostic branch adds trace output to the measured M-4 freeze
`45f5a6a05` at Kiln `93d449d29`. Map's decisions and claims are unchanged.
The two observers below each refused the same seven definition-body ranges
in the round-one EDTS. The logs show the retained projection, the placement
certificate and every expansion's vote in that observer.

Build against the diagnostic branch's exact gitlink. Set `store` to the
absolute path of a scratch copy of the kept `migrate-store`, including blobs
and shards. Set `out` to an absolute path for the replay output. The original
LLVM source paths must be available.

```sh
cargo build -p slip_cli --bin slip
target="${CARGO_TARGET_DIR:-$PWD/target}"
deps="$target/debug/deps"
mkdir -p "$out"
rustc --edition 2024 -L "dependency=$deps" \
  --extern "slip_exec=$(ls -t "$deps"/libslip_exec-*.rlib | head -1)" \
  --extern "slip_model=$(ls -t "$deps"/libslip_model-*.rlib | head -1)" \
  evidence/198-m4-body-trace/replay.rs -o "$out/replay"
plan=ca99dd739c2595a490ac362d06d6e0318d0c0a5d86f67137665eeeceba020943
transform=89b4493e20bb94b03ad8e73de296f737401ae2a32d593dbc55605862e71ee461
while read -r name observer; do
  "$out/replay" "$target/debug/slip" "$store" "$plan" "$store/basis.1" \
    "$transform" "$observer" llvm mason "$out/$name" 2> "$out/$name.trace"
done <<'READERS'
ScaledNumber aa42c82060347af2a8c2fc7f09be7b1096b6d237d8d391aa12dcd5f19dc1918b
Regex e4c492dcb5ddb2ba255d8a4d3b6c6e3765f7e9761ea279aae605bb5f0a55f861
READERS
rg '^m4 ' "$out" -g '*.trace'
```
