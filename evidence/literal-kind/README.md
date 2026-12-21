# Stringized runtime arguments in two assertion forms

At Slip afc852622 with Kiln 107764d22, two small changes to the context of
a stringized argument turn the location query from `Decays` to `Unknown`.
The requested answer is `Decays` in both cases, restricted to situations
where Kiln can prove the same runtime pointer use. A cast on its own does
not prove that property.

The common C++17 input is

```cpp
namespace old { int get(int); }
bool check(const char*, int);
struct Matcher { bool operator()(const char*, int) const; };
#define APPLY(v) check(#v, v)
#define CALL(x) APPLY(old::get(x))
void body(int x) { CALL(x); }
```

Each row changes only the replacement list of `APPLY`. The second image
renames the namespace to `acme` and spells the call `::acme::get(x)`.
The observed answers agree before and after this change.

| Replacement list | Observed | Requested |
|---|---|---|
| `check(#v, v)` | Decays | Decays |
| `Matcher()(#v, v)` | Unknown | Decays |
| `if (check(#v, v)) return` | Decays | Decays |
| `if (const bool ok = check(#v, v)) return` | Unknown | Decays |
| `(void)sizeof(#v)` | LengthObserved | LengthObserved |

The first four examples pass the literal to an ordinary runtime function
whose first explicit parameter is `const char*`. Each has exactly one
candidate and no template, constant evaluation or array reference. In the
last control the array bound is observable and there is no decay.

Run the [example](../../crates/slip_kiln/examples/literal_kind.rs) and
compare against the [recorded output](records.txt).

```sh
cargo run --quiet -p slip_kiln --example literal_kind | diff -u evidence/literal-kind/records.txt -
```

Each line gives the case, sole function definition, sole literal, literal
bytes, immediate implicit casts and result of
`stringized_literal_kind(session, loc)`. IDs are local to each parse.
The function definition identifies the enclosing `body` by construction.
The query at this pin accepts a location and supplies no holder ID. This
probe tests the Kiln classification alone. It does not establish why any
larger translation unit passes or fails verification.

## Replaying a retained judgment

From the repository root, point the build script at the `deps` directory
of a completed Slip build for this revision and profile. Use the same
Rust toolchain, host and compilation options. The script expects one
matching rlib each for Slip model, Kiln bindings, digest and Kiln driver.

```sh
bash evidence/literal-kind/build.sh target/release/deps
./literal-store "$store" "$plan" "$overlay" ErrorTest.cpp JSONTest.cpp Path.cpp > literal-kinds.log
```

Use the store directory, the full plan digest from the summary and the
full overlay digest from the **judgment of interest**. For example, the
first judgment of the first pass in a migration summary is available as

```sh
plan=$(jq -r '.plan' "$summary")
overlay=$(jq -r '.rounds[0].site_ladders.blame[0].overlay' "$summary")
```

The program reads the plan, overlay and blobs. It expects the original
pre-image and observer environment at the recorded paths. It checks the
disk contents of the overlay files against the pre-image digests and the
blobs against the post-image digests. It parses each selected command on
disk and then through Kiln's in-memory overlay. The store and source trees
remain unchanged. Every command with a main path ending in the supplied
path components is included. Use a longer suffix to narrow the selection.

The KG5 counts cover the whole translation unit. Literal lines report
macro-delivered tokens expanding in the main file, including ordinary
literals passed as macro arguments. Each line gives the expansion line and
column, expression and delivered location, Kiln's answer at that location,
immediate casts, argument hops back to the source token, the number of
tokens in Kiln's stringization record if present, and the literal value.
The hop count only describes provenance. Neither the count nor the casts
are an acceptance decision. This diagnostic does not run the verifier or
decide whether any argument's tokens are covered by edits.

## Comparing the edit claims of two judgments

To distinguish an identical image from identical edit evidence, run this
command once per judgment. Give the full decimal `verify_round` stored for
that judgment, without converting through a floating-point JSON number.

```sh
bash evidence/literal-kind/build.sh target/release/deps literal-claims claims.rs
./literal-claims "$store" "$plan" "$overlay" "$verify_round" Testing/Support/Error.h ErrorTest.cpp JSONTest.cpp Path.cpp
```

The default run reads retained records only. It validates the overlay ID
in each verify shard and prints the header blob IDs, replacement spans,
obligation keys, markable pre-image ranges, per-reader held bits and
failures, and string relaxation counters. Claim indices are local to one
overlay. Compare by pre-image range and key across overlays.

Set `CHECK_PRE=1` to also parse each original observer and run the
pre-image string claim check for this header. This requires the original
sources and observer environment. Only rows with a markable range enter
the pre-image check. The pre and post bits report the claim gates under a
namespace rule. They do not prove any particular literal passed the other
conditions of string relaxation.
