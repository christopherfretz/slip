# Broken basis (RQ-1): an explicit specialization stays (S2) while the primary template moves

`t.cpp` has six lines:

- a class template whose static data member is defined for the primary;
- an explicit specialization `unit<int>` that declares the member and
  defines it nowhere in the selection;
- a use of the member of both `unit<int>` and the primary (`unit<long>`).

```
slip: failed: <dir>/t.cpp: h_violation: broken basis (RQ-1): llvm::unit (π m, σ s)
migrate run: 2 round(s) (refusal_free), plan partial, 0 changed file(s), 1 frozen, 0 unfrozen-failed
```

`stay-explain.1` gives the reasons:

- `S2 member[virtual=0,used=1,incomplete=0] llvm::unit<int>`: the member is
  used and declared only, so the specialization stays.
- `S7 dependent_to_primary llvm::unit`: the primary stays through the
  specialization.

The plan's claim for `unit` (from `unit<long>`, the primary's own
definition) says it moves, so π ≠ σ and the map fails (`spec/migrate.md`
RQ-1). The observer is frozen.

Without the `unit<long>` use (or with no definition for the primary) the
plan is complete and nothing freezes.

The error occurs at Kiln `8a9607c93` and `05661c625`. It was found in LLVM
19.1.7's `unittests/Support/Chrono.cpp` (WP-364):

- `llvm::detail::unit` in `Support/Chrono.h` has explicit specializations
  for h, m, s, ms, us and ns, defined in `lib/Support/Chrono.cpp`.
- The test formats both those durations and `microfortnights`, whose
  period has no specialization.

## Run

From this directory, with a release `slip`:

```sh
d=$PWD
printf '[{"directory":"%s","file":"%s/t.cpp","arguments":["clang++-19","-std=c++17","-c","t.cpp","-o","t.o"]}]\n' "$d" "$d" > compile_commands.json
mkdir -p r
SLIP_HARNESS=1 slip migrate run --db compile_commands.json --from llvm --to mason \
  --store store --max-rounds 8 --patch p.patch --vfs v.json --declared d.decl \
  --rounds-dir r --summary s.json --relative-to "$d" --owned "$d" -j 1
```
