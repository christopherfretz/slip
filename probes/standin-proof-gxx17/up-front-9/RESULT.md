PARTIAL — 35 of 104 readers judged, all unknown. Of these, 34 report `NotCovered(place where a function is emitted)` and one reports `DestinationAmbiguous`. No final compiled cross-check or acceptance count is available.

# Fourth digest pass on the stand-in reduced from real code

Slip `98eb8fab15513bc5da64e38b0b302f140113e042` with Kiln
`f8af9c798238afdce0687b930bd875ef2166236a`. UNLANDED, unreviewed.
Only the Kiln pin changed in Slip. Clang Basic into full LLVM, aarch64,
GNU++23, g++ 13.3.0 and libstdc++ 13, level 22, closed world, `-DNDEBUG`.
Two workers, 9 GiB scheduling budget. The source, 104 database commands,
318 owned files and four policy stays matched the [previous pass](../up-front-7/RESULT.md).
This run used a fresh store, plain mode, `--outcome-digest first
--cross-check-compiled` and `SLIP_MEASURE_UNKEYABLE=1`.
`SLIP_TRIAL_REACH_HOLDS` was unset. No final plan summary was written.

## What changed

[Readers and exact reasons](readers.tsv) lists all 35 completed shards
of the second judgment. The first judgment is excluded. The 69 remaining
readers have no result here.

| Previous verdict | Now unknown due to emission order | Now unknown due to move construction |
|---|---:|---:|
| Equal | 25 | 0 |
| Equal in core | 2 | 0 |
| Unknown | 7 | 1 |
| Different | 0 | 0 |

`SourceManager.cpp` retains its source-side `DestinationAmbiguous` refusal
for `clang::operator==` and
`llvm::operator==(const llvm::DenseMapIterator<clang::FileID, Entry> &, const llvm::DenseMapIterator<clang::FileID, Entry> &)`.
The other 34 readers have a unit-wide reason with no source or image prefix.
Kiln's `outcome/order.rs:102` supplies the emission-place reason.
Slip's `crates/slip_refactor/src/relocate/requalify/outcome.rs:94`
returns immediately for a unit unknown with a reason. It does not
record the side or list the individual row comparisons.

All 35 shards have empty live row counts and no example key or place.
There is no `UndecidedQualifier` row to split. This gives no evidence
that previous unknown rows were resolved. Separately, the measurement
logs still identify the reference from `FileManager.cpp`, key
`9085c1946a5dde364ce4a7c61de79a15`, as
`RefersToUnkeyable(Unsupported)` on both sides. The referenced declaration
is the `CXXRecord` for `hash_state` at `llvm/ADT/Hashing.h:252:8`.

## Visibility in the input commands

The digest does not account for these options. [Per-command flags](visibility.tsv)
uses 1 for present and 0 for absent, counting each option at most once per command.

| Option | Commands of 104 |
|---|---:|
| `-fvisibility=hidden` | 0 |
| `-fvisibility=protected` | 0 |
| `-fvisibility-inlines-hidden` | 104 |
| `-fvisibility-ms-compat` | 0 |

The run was stopped deliberately with SIGTERM after 1,421.54 seconds
because the new emission-order check obscured the reader comparisons.
Sampled pool use peaked at 9.37 GiB of 16 GiB. Both workers exited,
all slots returned, and all 318 file hashes and timestamps matched the
pre-run snapshot.

## Does the unchanged source suffice?

Yes for both readers checked. The saved Slip reason in `Lexer.cpp` and
`ModuleMap.cpp` is exactly `NotCovered(place where a function is emitted)`,
without a `source:` or `image:` prefix. I parsed each original file with
Kiln at the measured pin and compared its identity outcome to itself.
Each source alone gave the result below. This does not determine whether
the moved image alone would also give it.

```text
unit Unknown(NotCovered(Fact("place where a function is emitted")))
self Unknown(Some((Before, NotCovered(Fact("place where a function is emitted")))))
```

For these two probes I used each command's database working directory
and arguments, replacing the compiler driver with the [identity probe](identity.rs),
adding `-fsyntax-only` and removing `-c`, `-o` and its operand, and
`-fno-lifetime-dse`. The standalone front end rejects the latter GCC flag.
The visibility, C++ dialect and optimization options were preserved.

## Reduced from real code

The smallest reproducer I found is [mini.cpp](mini.cpp). It needs an
explicit instantiation definition and a call, with no header or visibility
option. This is an identity comparison, with no namespace move.

```cpp
template<int> void f() {}
template void f<0>();
void g() { f<0>(); }
```

The [class member case](member.cpp) reproduces with an explicit
instantiation declaration.

```cpp
template<int> struct A { void f() {} };
extern template struct A<0>;
void g(A<0>& a) { a.f(); }
```

| Case | As shown | Omit line 2 | Omit caller | Toggle `extern` on line 2 |
|---|---|---|---|---|
| Function template | Unknown | Equal | Equal | Equal |
| Class template | Unknown | Equal | Equal | Unknown |

Every unknown in the table has the emission-place reason printed above.
The [standard-library example](string.cpp) also reproduces. Including
`<string>` alone gave Equal. These reductions establish sufficient
conditions for the result. The unit reason does not identify which
caller and callee triggered it in either original reader.

### Commands

The probe uses the public Kiln driver entry point. It requires a clean
release dependency directory for the measured Slip commit and submodule
pin. Run the first command in that checkout, with `CARGO_TARGET_DIR`
set to an absolute build directory. Then run the remaining commands
beside the four source files in this report.

```sh
cargo build --release -p slip_cli --bin slip
dep="$CARGO_TARGET_DIR/release/deps"
rustc -C lto=thin -C opt-level=2 --edition=2024 -L "dependency=$dep" --extern kiln_driver="$(echo "$dep"/libkiln_driver-*.rlib)" identity.rs -o identity
./identity -std=gnu++23 -fsyntax-only mini.cpp
./identity -std=gnu++23 -fsyntax-only member.cpp
./identity --gcc-install-dir=/usr/lib/gcc/aarch64-linux-gnu/13 -std=gnu++23 -DNDEBUG -fsyntax-only string.cpp
```
