UNLANDED PROOF BRANCH, PARTS UNREVIEWED, HOLDS BY HAND POLICY, SOURCE PREPARED BY HAND AT 27 PLACES.

# Why holding StringSizerHelper did not clear judgment 4

Slip ef30820c010c628a406b3b08d430cc90fa709721, Kiln 4b3c3cae9c1e3a91525dad8657591469e6f1cb53.
All figures below carry the label above. The small C++17 controls use the same proof binary and g++ 13 on aarch64. They are separate from the stand-in.

**A changed callee published in the better-match control.** An unrelated function with a moved name supplied the emitted code. Both assertions were true and both executables returned zero, yet the image called a different operator in constant evaluation. The proof tool recorded the change. This is a wrong result under a same-callee requirement. I found no such change in the StringSizerHelper instantiations.

**Cause (i).** Five overloads moved out of ordinary lookup for a dependent `<=` in a class that stayed. Its strict member list includes the assertion's content key. The assertion and class passed the relaxed comparison, which still sends these rows to the compiler. That reader emitted nothing written with a moved name, so the comparison could not release them.

## One reader, three judgments

For `lib/Basic/DiagnosticIDs.cpp` the same `declarations` row was `Changed` at `include/clang/Basic/AllDiagnostics.h:31:38` in all three judgments. The `what` field was empty. The unit is the class template `clang::StringSizerHelper`, key
`11add06555dfc7b99d050a5017b3377d124b614e8fc9f3a1cb2781dd034c6987`.
Digest and member-key prefixes follow.

| Judgment | Source → image strict digest | Image namespace | Assertion key, source → image |
|---|---|---|---|
| J2 | ab0e5295aa69ffde → 55679312ae7ac967 | llvm | a24129c67d9564 → 48f4fdd9688ffe |
| J3 | ab0e5295aa69ffde → f7b3fd00afe891fe | clang | a24129c67d9564 → b922e52afa83d0 |
| J4 | ab0e5295aa69ffde → f7b3fd00afe891fe | clang | a24129c67d9564 → b922e52afa83d0 |

The J2 hold worked. In J4 the header itself was unchanged. In all three field replays the only differing class bytes were in field 62, `members-other`, first difference at byte 205. The enum retained key `d1fad655…`. In J4 the assertion's strict digest went from `c1578c515ac7622e…` to `e2d02c73d96632f9…`. Replaying the removed and added keys separately located the difference at field 52, byte 323, `oper_lookups` for `SizeOfStr <= FieldType(~0U)` at line 33.

The source found six candidates. J2 also had six in the image, but the LLVM StringRef comparison (`46319585…`) replaced the SourceLocation comparison. After the hold the difference changed. In J4 only the SourceLocation overload (`b179e0c6…`) remained, already held by reach. The five templates in `CustomizableOptional.h:133,181,186,241,246` went to llvm. The edit in that header changed the namespace on line 20. The candidate list therefore changed even when the class text and placement did not. See `crates/slip_digest/src/templ.rs:558–567`, `decl_scope.rs:85–95`, `keys.rs:659–675` and `decl_class.rs:584–610` for the template, assertion, content key and member encoding.

### 1. Where relaxed comparison ends

* **Assertion equal.** Its removed/added keys paired. The pair would fail on different relaxed bytes at `crates/slip_verify/src/compare.rs:1398–1419`. The reader recorded three assertion pairs, including this one. In `crates/slip_digest/src/relax.rs:1421–1424` the map stores the finalized relaxed digest under the assertion key.
* **Class equal.** The class joined the 167 `SetsOnly` changes. Unequal relaxed digests would fail at `compare.rs:1461–1464`. `decl_class.rs:584–610` supplies the relaxed member list. The classification preserves the strict findings (`compare.rs:1724–1735`). There was no subsequent refusal of equality in that step. `crates/slip_verify/src/outcome.rs:483–488` passes the class and paired assertion on as undecided rows. A removed/added pair counts once there.

### 2. Why the compiler did not release them

In `crates/slip_cli/src/migrate_run/second.rs:131–140,455–468`, release requires an answer for this reader, its own compiler (`instead == None`), `Answer::Same`, `same.moved > 0`, no bar from `rows::held`, and a closed world. Lines 135–136 refused the reader at **`same.moved == 0`**, giving “the compiler emits nothing that is written with a moved name”. The count concerns emitted entities with moved names, not the number of planned moves or the particular changed row. See `crates/slip_cli/src/emitted/compare.rs:217` and `crates/slip_cli/src/emitted/judge.rs:104–105`.

`second/rows.rs:23–35` always bars `Unknown`. The optional `--hold-unseen-rows` also bars non-compiled or further rows. It was off. Both `site_is_a_class` and compilation not known can thus pass when the other conditions hold. The 18 J18 constructor readers passed those tests. The extra function in the controls below changes the emission test without changing the assertion.

### 3. What is known about the result of the assertion

* For `S<1,unsigned>` the seven derived units matched. For the stand-in, the same 342 specializations were present in J2, J3 and J4 (324 unsigned short and 18 unsigned char). The holder join accounts for 1,026 specialization, definition and operand keys. No differing derived row for any instantiation was found. The two J4 derived groups for `AllDiagnostics.h` each have 2,394 units, zero indeterminate, digest `26611f657246804498bf957f1e091d503d1a57a94914adcc031094118a03da68`.
* These are integral operands, so the operator is built-in on both sides. Successful instantiation requires the assertion to be true on both sides. **Inference** comes from those types and successful compilation. The assertion writer records the expression, not a separate Boolean `<value>` (`decl_scope.rs:85–95`). Equal derived digests do not constitute a separately recorded truth value.
* With a class operand moving together with its overload, ADL still selected the same entity, key prefix `1aaefdba`. With the better match below, the derived operands record changed at byte 3, from `cad4e831…` to `4db390e5…`. Independent AST dumps confirmed the change. Equal generated code alone does not establish equal compile-time callees.

## Reproduce in fresh directories

Each example supplies `ro/lib.h` and `src/a.cpp`. Use a new directory for each variant. Set `SLIP_BIN` to the proof binary. The following is the invocation on the measured host. The wrapper drops the front end's GCC installation hint before invoking g++. The recording wrapper also logged assembly invocations.

```bash
P=$PWD
mkdir out
printf '%s\n' 'stay legacy::S' >policy
# Apply the policy variations below here. Use an empty policy for automatic holds.
cat >out/gcc-wrapper <<'WRAP'
#!/bin/bash
args=()
for arg in "$@"; do
    case "$arg" in --gcc-install-dir=*) continue ;; esac
    args+=("$arg")
done
exec /usr/bin/g++-13 "${args[@]}"
WRAP
chmod +x out/gcc-wrapper
g++-13 -std=c++17 -DNDEBUG -Iro -c src/a.cpp -o out/a.o
cat >out/compile_commands.json <<DB
[{"directory":"$P","file":"$P/src/a.cpp","arguments":["/usr/bin/g++-13","--gcc-install-dir=/usr/lib/gcc/aarch64-linux-gnu/13","-std=c++17","-DNDEBUG","-I$P/ro","-c","$P/src/a.cpp","-o","$P/out/a.o"]}]
DB
export SLIP_HARNESS=1 SLIP_REQUAL_CENSUS=1 SLIP_MUT_ADL=none SLIP_TRIAL_REACH_HOLDS=1
opts=()
if test -s policy; then opts=(--policy policy); fi
"$SLIP_BIN" migrate run --db out/compile_commands.json --from legacy --to acme \
  --closed-world --placement-assumptions --judged-control --judge-rounds "${J:-4}" \
  --max-rounds 12 --relative-to "$P" --owned "$P/src" --readonly "$P/ro" \
  --store out/store --compiler "/usr/bin/g++-13=$P/out/gcc-wrapper" \
  --patch out/final.patch --declared out/declared --vfs out/vfs.json \
  --rounds-dir out/rounds --summary out/summary.json -j 2 --memory 9G "${opts[@]}"
for shard in out/store/shards/*/verify.*/*.shard; do "$SLIP_BIN" dump "$shard"; done
```

### A. Candidate list changes, built-in selection stays the same

`ro/lib.h`

```cpp
#pragma once
namespace legacy { struct Y {}; bool operator<=(Y,Y); }
```

`src/a.cpp`

```cpp
#include "lib.h"
namespace legacy {
struct X {};
bool operator<=(X, X);
}
namespace legacy {
template<unsigned N, class T> struct S {
  static_assert(N <= T(~0U), "small");
  enum { size = N };
};
}
static_assert(legacy::S<1, unsigned>::size == 1);
int main() { return 0; }
```

* Empty policy. The log says `stays legacy::S: finding`, then `stays all of …/src/a.cpp: 2 mover(s) held back, finding: Changed`. The class was held before the second rejection. Result `base_verified`, zero movers, three stayers, `nothing to publish`.
* With `stay legacy::S`, the same class change and removed/added assertion remain. The emitted-name count is zero. Same final result.
* Nearest policy control. Append `stay legacy::operator<=(legacy::X, legacy::X)`. Result `refusal_free`, published, one mover and two stayers. X moves, the operator stays with its argument types qualified. The finding disappears.
* Nearest source control. Keep only the class hold, set `J=3` and replace main with the last two lines of B. Output `released by the code comparison alone: 2 row(s) that differ`, both `site_is_a_class`, one changed S and one removed+added assertion. Published.
* Selected moved operator control. In A replace the X declaration with `struct X { constexpr explicit X(unsigned) {} };`, its operator with `constexpr bool operator<=(long, X) { return true; }` and the instantiation with `legacy::S<1, legacy::X>`. The same callee follows X via ADL. Holding S alone gives nothing to publish. Adding the same emitted function releases the same two class rows and publishes.

### B. A moved, better match replaces the callee

Use `J=3` and only `stay legacy::S`.

`ro/lib.h`

```cpp
#pragma once
namespace acme {
struct X { constexpr explicit X(unsigned) {} };
constexpr bool operator<=(long, X) { return true; }
}
```

`src/a.cpp`

```cpp
#include "lib.h"
namespace legacy {
template<unsigned N, class T> struct S {
  static_assert(N <= T(~0U), "small");
  enum { size = N };
};
}
namespace legacy {
template<class T> constexpr bool operator<=(unsigned, T) { return true; }
}
static_assert(legacy::S<1, acme::X>::size == 1);
namespace legacy { int emitted() { return 0; } }
int main() { return legacy::emitted(); }
```

The function template is declared after S. Moving it into the associated namespace of X makes it available through ADL. Its unsigned parameter is an exact match. The source uses `bool(long, X)`, the image `bool(unsigned int, acme::X)`.

* Replace the last two lines with `int main() { return 0; }`. Verify finds one `DerivedChanged` on `legacy::S<1, acme::X>::<definition>::<operands>`. The compiler emits nothing written with a moved name. Output `base_verified`, `nothing to publish`.
* As printed, the **same** finding gives `released, site_is_a_class: …/src/a.cpp:3: derived_changed` on that operand unit. Output `refusal_free`, `judged control: published, 1 judgment(s)`. The unrelated emitted function supplies coverage for the reader.
* Changing the template's return to false makes the image fail with `static assertion failed due to requirement '1U <= acme::X(~0U)': small`. No publication.

For the published examples the following separate build and AST check gave exit zero in both trees. The operator references in B differed as above.

```bash
mkdir checked
cp -R ro src checked/
(cd checked && patch --batch --fuzz=0 -p0 < ../out/final.patch)
for d in . checked; do
  (cd "$d" && g++-13 -std=c++17 -DNDEBUG -Iro src/a.cpp -o exe && ./exe)
  (cd "$d" && clang++-19 -std=c++17 -DNDEBUG -Iro -fsyntax-only \
     -Xclang -ast-dump src/a.cpp >ast)
  grep 'DeclRefExpr.*operator<=' "$d/ast" || true
done
```

## Single-reader test of the hold

I replayed one judged step with just the DiagnosticIDs command, restricting ownership and the plan-2 holds to that reader and adding the five missing operator keys. All three StringSizerHelper findings disappeared. This is the smallest direct set of additional overload holds that restores the six-member ordinary candidate list. I did not establish a globally minimal policy under transitive holds.

The original J4 had 175 unattributed findings (167 changed, four removed, four added). Matching by kind and key, **169 survived**. Besides the three StringSizerHelper rows, a PointerIntPairInfo assertion pair and a PointerIntPair comparison disappeared. Seven new changes concerned CustomizableOptional comparisons. The control therefore had 172 changed, two removed and two added, and still failed the emitted-name test. The 1,531 derived-indeterminate rows are separate and remained. The other findings cannot all be consequences of StringSizerHelper. J4's broad hold cost 186 input movers, three S7 and three by reach. Clearing the first finding alone did not clear the reader.

## Stored run checks

Runs 3, 5a and 5c each recorded zero unhonoured stays and zero hold violations. All 104 compile commands define NDEBUG. Ordinary assertions are disabled, static assertions still apply.

**Readers left open for no emitted moved name.** The reconstructed counts for J1 through J18 are
`1 1 1 1 0 0 0 0 0 0 0 0 0 0 0 0 0 0`.
DiagnosticIDs.cpp alone incurred 175 finding refutations per judgment through J4. After that it had no unwaived findings. The only later reader refutations were diagnostics. The summary lists exactly this one unconfirmed reader and this reason. It retains the first reason per reader subject to replacement if verification later accepts it (`crates/slip_cli/src/migrate_run/second.rs:433–442`). The counts join that evidence to the judgment traces. The store does not print an independent reason string for each occurrence.

**J18 released zero `site_is_a_class` rows and zero `DerivedChanged` rows in any place class.** The check used both `released_by_code_comparison.rows` and the individual `emitted[].undecided.differing` entries in the final summary. J18 released 50 differing rows in 18 readers. Of 32 derived-indeterminate rows, 27 belong to raw_ostream.h and five to HashBuilder.h. Across these 32, 22 are compiled here and ten have compilation not known. The other 18 are changes to the same SearchDirIteratorImpl constructor, HeaderSearch.h:231, key prefix `9996a7c1a55d`. On both sides the holders are `not_recorded`, with no other reader supplying compilation. Replaying one per digest pair located different candidate lists for unary `&` in `HS(&HS)`. HS and Idx reference keys agree. Eleven readers replaced a single candidate, six went from two to five, one from one to five. These records do not demonstrate a different selection.

The first interval includes survey. Columns give elapsed seconds since the preceding judgment, verify-job wall seconds, readers judged/reused, cached pre-images and added direct pins. Cached pre-images still required a front-end run. Propagated S7 stays are separate.

```text
J1 577.93 / 144.95   104/0   0   +0
J2 194.06 / 172.64   104/0   69   +1
J3 304.64 / 125.04   104/0   69   +0
J4 169.03 / 160.89   104/0   100   +189
J5 299.53 / 120.97   104/0   68   +0
J6 177.80 / 162.23   104/0   99   +130
J7 279.36 / 115.00   104/0   68   +0
J8 165.87 / 152.93   104/0   93   +1
J9 271.42 / 116.23   104/0   68   +0
J10 147.89 / 139.67   104/0   93   +4
J11 268.28 / 115.27   104/0   68   +0
J12 149.77 / 140.98   104/0   93   +1
J13 284.38 / 127.56   104/0   78   +0
J14 147.91 / 139.50   104/0   93   +11
J15 283.47 / 124.57   104/0   78   +0
J16 151.86 / 142.67   104/0   93   +194
J17 300.41 / 146.25   104/0   97   +0
J18 153.88 / 145.47   104/0   100   +0
```
