# ROUTES_COMPLETE missing for an explicit function template specialization used as a value

`t.cpp` is two lines: it names the specialization `f<int>` with explicit
template arguments, not as a call, and converts it to a function pointer.
Kiln records the lookup without `ROUTES_COMPLETE`, and Slip refuses the
observer (`spec/migrate.md` §2.2, kind 7):

```
slip: failed: <dir>/t.cpp: lookup_unknown: f<int>(int) has an incomplete route set (missing ROUTES_COMPLETE; `spec/migrate.md` §2.2, kind 7)
```

The following are recorded completely and do not fail:

- `void (*p)(int) = f;` (deduced from the target type)
- `void g() { f<int>(0); }` (a call)

The error occurs at Kiln `41c1fb1ce`, `8a9607c93` and `05661c625`.

It was found in LLVM 19.1.7's `third-party/unittest/googletest/src/gtest-all.cc`
(`ForEach(listeners_, Delete<TestEventListener>)` in `gtest.cc`). Because
the plan refuses this one observer, a `corpus migrate` run over the
`SupportTests` link closure is blocked for all of its 297 units (WP-364).

## Run

From this directory, with a release `slip` built at the Kiln pin under
test:

```sh
d=$PWD
printf '[{"directory":"%s","file":"%s/t.cpp","arguments":["clang++-19","-std=c++17","-c","t.cpp","-o","t.o"]}]\n' "$d" "$d" > compile_commands.json
mkdir -p r
SLIP_HARNESS=1 slip migrate run --db compile_commands.json --from llvm --to mason \
  --store store --max-rounds 8 --patch p.patch --vfs v.json --declared d.decl \
  --rounds-dir r --summary s.json --relative-to "$d" --owned "$d" -j 1
```

It exits 1 with `migrate run: 1 round(s) (fold_error), plan refused`.
