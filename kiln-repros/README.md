# Reproduction material for Kiln requests K1-K3

Extracted from one Slip migrate run (store, summary, compile database). Each
directory has a README (the problem, the rows, what Slip needs from Kiln),
the compile commands of the units involved (`compile_commands.json`, paths
rewritten) and the store's rows verbatim (TSV, paths rewritten).

- Kiln revision of the run: `833461032d3a18f3000214a1c021e1194c3f64ae` (Kiln 1.4.0+833461032).
- LLVM 19.1.7 (llvmorg-19.1.7), configured with CMake for Linux aarch64,
  `clang++-19`, `-std=c++17`, glibc 2.41 headers (`/usr/include`), Kiln's own
  resource headers (`$KILN/resource/include`).
- Paths: `$LLVM_SRC/` = the `llvm/` directory of the LLVM source tree,
  `$LLVM_SRC/../` = the monorepo root (googletest is under
  `$LLVM_SRC/../third-party`), `$LLVM_BUILD/` = its CMake build tree (generated `.inc` headers live in
  `$LLVM_BUILD/include/llvm/...`), `$KILN/` = a Kiln checkout at the revision
  above. `/usr/include` is the system's.
- Run: Slip `migrate` renaming the root namespace `llvm` -> `mason` over 398
  units (SupportTests + lib/IR closure), closed world, 6 rounds.

- `K1-placement/`: a wrap cut refused by the all-configurations placement
  proof with no directive between the opening and the cut; the 9 conditional
  arms that block cuts run-wide.
- `K2-directive-witness/`: `using namespace llvm;` whose visibility is
  decided from a capped sample; the moved key set it pins.
- `K3-anchor-unnamed/`: dependent qualified calls (`llvm::sort(`,
  `llvm::bit_width<T>(`, `llvm::make_range(`) with no found entity and no
  candidate set.
