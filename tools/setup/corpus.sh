#!/bin/bash
# corpus.sh: fetches and configures the LLVM corpus (LLVM 19.1.7, 2.2 GB of source, about 5 minutes on a quiet 64-core host).
# Run it in a slip worktree with its kiln submodule. `status` has to say: database 4073 entries, generated done.
. "$(dirname "${BASH_SOURCE[0]}")/../env.sh"; mkdir -p "$SLIP_CORPUS_DIR"
bash "$SLIP_TOOLS/setup/heavy.sh" cargo xtask corpus fetch llvm && cargo xtask corpus configure llvm && cargo xtask corpus status llvm
