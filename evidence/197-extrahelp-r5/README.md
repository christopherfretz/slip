# CommandLine.cpp guarded-pair replay

The judged slice differed by one mover at Slip `e497d0d3d` against
`8891ef519`, both at Kiln `d52e3d1b9`. Round 5's new refusals in
`CommandLine.cpp` are the semicolon of `using namespace cl;`
(1772–1773) and the first `extrahelp` of the constructor definition
(13354–13363). The only added pin is `llvm::cl::extrahelp`.

Use the original inputs, original Kiln resource directory and a scratch
copy of the retained migration store. This runs one map job from the
exact round-5 basis, checks the replay's input identities, and logs the
guard's binding and emptiness decisions. Every early exit names its
stage, including the planned openings and checked directive anchors.
Projection errors carry only typed reasons and file basenames with offsets.

```sh
cargo build -p slip_cli --bin slip
target_dir="${CARGO_TARGET_DIR:-target}"
deps="$target_dir/debug/deps"
probe=evidence/197-extrahelp-r5
rustc --edition 2024 -L "dependency=$deps" \
  --extern "slip_exec=$(ls -t "$deps"/libslip_exec-*.rlib | head -1)" \
  --extern "slip_model=$(ls -t "$deps"/libslip_model-*.rlib | head -1)" \
  "$probe/replay.rs" -o "$out/replay-extrahelp"
"$out/replay-extrahelp" "$target_dir/debug/slip" "$store" \
  e49510cec5f8f0136f2a3c3dd88c3686e683dca937d58c7857021a8e7920e259 \
  89b4493e20bb94b03ad8e73de296f737401ae2a32d593dbc55605862e71ee461 "$out"
rg --no-filename '^guard-check ' "$out"/round-5/*.trace
```

Publish only filtered trace rows after checking them for local paths.
