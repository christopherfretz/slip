# KR22 — diagnose Android availability on namespaces and declarations

A request from Slip to Kiln. **Sent.** Kiln WP-4305 and WP-4306 are planned
to land together. The findings below apply to Slip's Kiln pin
`d3d1d6964`. [Kiln WP-4305](https://github.com/christopherfretz/kiln/pull/1183),
[Kiln WP-4306](https://github.com/christopherfretz/kiln/pull/1185)

## The Slip need (live wrong-answer danger on Android)

Kiln currently **rejects darwin targets** (`unsupported target 'arm64-apple-macos11'`), so darwin translation units fail closed at `parse`/`declare` today (`review-probes/268` `d01`–`d04`).

The **live wrong-answer danger is Android** (`--target=aarch64-linux-android30`), which Kiln **accepts**. On Android targets, clang honours `__attribute__((availability(android, ...)))` on a namespace opening the same way it honours `deprecated` and `unavailable`: a use of the namespace when that opening is the latest errors for `unavailable` or `obsoleted=...`, and warns (`-Wdeprecated-declarations`, becoming an error under `-Werror=deprecated-declarations`) for `deprecated=...`.

At Slip's `main` pin `d3d1d6964`:
- `kiln_ast::attr::AttrKind` has `DEPRECATED` and `UNAVAILABLE`, but **no `AVAILABILITY` variant** (`kiln_ast/src/attr.rs`).
- `kiln_sema/src/attr_triage.rs:142` classifies `"availability"` as Class C (`ANALYSIS`, `"diagnostics or static analysis only"`), and `kiln_sema/src/attr_args_table.rs:68` marks its clause `F_CUSTOM` (`0x002`, skipped by the parser).
- Consequently, Kiln attaches no `AttrNode` to the namespace opening (`AttrArena::of_decl(ns)` is empty) and emits neither the deprecation warning nor the unavailability/obsoletion error on Android targets.

Because Kiln accepts `--target=aarch64-linux-android30` and silently drops `availability(android, ...)`:
- Slip's verifier (`crates/slip_digest/src/attrs.rs`) sees identical pre- and post-images and returns **`verified` (a wrong answer)** even when `clang++-19 --target=aarch64-linux-android30` **rejects the post-image with a hard compile error** (`a01` `unavailable` reordered, `a02` `obsoleted=29` reordered, `a03` `deprecated=24` reordered under `-Werror=deprecated-declarations`, and `a05` `unavailable` added on one opening).
- Once Kiln supports darwin targets (`--target=arm64-apple-macos11`), the identical bug will apply to `availability(macos, ...)` as well.

## Reproductions (clang 19.1.7)

### Primary (live WA on Android): `a01` (`availability(android, unavailable)` reordered)

From `origin/review-probes/268` (`200481f5e`), `a01-android-avail-unavailable-reordered` (`--target=aarch64-linux-android30`, rule `relocate legacy => :: acme`):

```cpp
// pre/m.cpp (clang++-19 exits 0)
namespace legacy __attribute__((availability(android, unavailable))) { int a() { return 1; } }
namespace legacy { int b() { return 2; } }
int u() { return legacy::b(); }
```

```cpp
// post/m.cpp (clang++-19 exits 1; Slip verifies!)
namespace acme { int a() { return 1; } }
namespace acme __attribute__((availability(android, unavailable))) { int b() { return 2; } }
int u() { return acme::b(); }
```

Command and output with `clang++-19` (Debian clang version 19.1.7):

```text
$ clang++-19 --target=aarch64-linux-android30 -std=c++20 -fsyntax-only pre/m.cpp
(exit 0, no diagnostics)

$ clang++-19 --target=aarch64-linux-android30 -std=c++20 -fsyntax-only post/m.cpp
post/m.cpp:3:22: error: 'acme' is unavailable: not available on Android
    3 | int u() { return acme::b(); }
      |                      ^
post/m.cpp:2:11: note: 'acme' has been explicitly marked unavailable here
    2 | namespace acme __attribute__((availability(android, unavailable))) { int b() { return 2; } }
      |           ^
1 error generated.
(exit 1)
```

### Other Android WA shapes (`a02`, `a03`, `a05`)

These shapes compile in `pre`, fail with exit 1 in
`clang++-19 --target=aarch64-linux-android30` on `post`, and return
`verified` at Slip's current pin. Their tests name the applicable Kiln
work package.

- **`a02` (`obsoleted=29` reordered):**
  `namespace acme __attribute__((availability(android, introduced=21, obsoleted=29))) { int b() { return 2; } }` → `error: 'acme' is unavailable: obsoleted in Android 29` (exit 1).
- **`a03` (`deprecated=24` reordered with `-Werror=deprecated-declarations`):**
  `namespace acme __attribute__((availability(android, introduced=21, deprecated=24))) { int b() { return 2; } }` → `error: 'acme' is deprecated: first deprecated in Android 24 [-Werror,-Wdeprecated-declarations]` (exit 1).
- **`a05` (`unavailable` added on one opening):**
  `pre`: `namespace legacy { int a() { return 1; } } int u() { return legacy::a(); }` → `post`: `namespace acme __attribute__((availability(android, unavailable))) { int a() { return 1; } } int u() { return acme::a(); }` → `error: 'acme' is unavailable: not available on Android` (exit 1).
- **`sw04` (C++11 `[[clang::availability(...)]]` spelling on Android):**
  `namespace [[clang::availability(android, unavailable)]] acme { int b() { return 2; } }` has the exact same behavior (`clang++-19 --target=aarch64-linux-android30` exits 1; Kiln drops `[[clang::availability(...)]]` under `attr_triage.rs:142` `G | CL`, so Slip returns `verified`; pinned as `wp268_fr1_sw04_android_cxx11_clang_availability_unavailable`).

### Secondary (darwin, currently fails closed at target check): `cxx/e6.cpp`

Source (`cxx/e6.cpp` from `origin/review-probes/261` at `713ca3fd0`):

```cpp
namespace n { int a(); }
namespace n __attribute__((availability(macos, introduced=10.1, deprecated=10.2))) { int b(); }
int u() { return n::a(); }
```

```text
$ clang++-19 --target=arm64-apple-macos11 -std=c++20 -fsyntax-only e6.cpp
e6.cpp:3:19: warning: 'n' is deprecated: first deprecated in macOS 10.2 [-Wdeprecated-declarations]
    3 | int u() { return n::a(); }
      |                   ^
e6.cpp:2:11: note: 'n' has been explicitly marked deprecated here
    2 | namespace n __attribute__((availability(macos, introduced=10.1, deprecated=10.2))) { int b(); }
      |           ^
1 warning generated.
```

Hard-error variants on `--target=arm64-apple-macos11`: `obsoleted=10.5` (`error: 'n' is unavailable: obsoleted in macOS 10.5`) and `unavailable` (`error: 'n' is unavailable: not available on macOS`), both exit 1. On plain Linux (`x86_64-unknown-linux-gnu` / `aarch64-unknown-linux-gnu`), clang ignores both `macos` and `android` availability attributes (exit 0, no warning).

## What is asked

1. Parse and represent `__attribute__((availability(...)))` (and
   `[[clang::availability(...)]]`) on declarations, including namespace
   openings. Record the platform, introduced/deprecated/obsoleted bounds,
   unavailable and strict flags, and optional message and replacement.
2. On Android, diagnose uses of attributed functions and classes as Clang
   does, along with namespace uses governed by the latest opening.
   Preserving the platform distinction keeps iOS availability inert on
   Android. Preserve the distinction between a strict future API (a hard
   error) and a non-strict one. Darwin coverage follows when Kiln accepts
   that target.
3. Emit `EXTERN_WEAK` for an external function or variable reference that
   Clang weakens when its non-strict Android introduction exceeds the
   deployment API. Availability on a namespace opening leaves the member's
   symbol binding alone.

## Size and the migration

**M**: custom attribute clause parser, `AttrKind` + operand representation, and platform/version check in `deprecated.rs`. Does not block Linux desktop/server migrations (`*-linux-gnu`); **is a live wrong-answer (WA) defect on Android targets** (`*-linux-android*`) that Kiln already accepts.

## What Slip does until then

The hard diagnostic pins in `crates/slip_cli/tests/verify.rs` require
`not_verified`, exactly one `not_parsed` observer, and a
`slip: not_parsed:` diagnostic.

| Kiln work package | Pins | Coverage |
|---|---|---|
| WP-4305 | `a05`, `m06`, `m08` | Added unavailable namespace, strict future API, pragma applied to a namespace |
| WP-4306 | `a01`–`a03`, `sw04` | Reordered namespace attributes, including the C++11 spelling |
| WP-4306 | `m01`, `m02`, `m04`, `m25` | Unavailable or strict future function, obsoleted function with replacement, unavailable class |
| WP-4306 | `x13`, `x16`–`x19`, `x22`, `x29`, `x31`, `y10` | x86 Android target and unavailable variable, enumerator, typedef, C++11 function, function template, field, pragma-attributed function, and constructor |
| WP-4306 | `x14d` | Malformed platform argument on a function |

WP-4305's namespace guard rejects the pre-images of `a01`–`a03`
and `sw04`. Those pins target full availability semantics in WP-4306,
which is planned to land with WP-4305. In the WP-4306 r1 reviewer log
(`45689b901`), `x12` stopped at a rejected pre-image on
`armv7a-linux-androideabi21`, while Clang accepted that pre-image. This
leaves its post-image verdict unmeasured in that replay. The bare arity
cases `x14`, `x14b`, and `x14c` track WP-4415 under [KR24](KR24-attribute-subject-diagnostics.md).
[WP-4306 reviewer probes](https://github.com/christopherfretz/slip/blob/0a630a5e70bc7e4149d39e31071816db31729418/crates/slip_cli/tests/zz_review268r2/logs/probes-k4306r1.log)

### Non-strict Android availability and symbol binding

The fresh Clang 19.1.7 replay ([`evidence/wp268-clang19-r2-probes.tsv`](evidence/wp268-clang19-r2-probes.tsv), regenerated in WP-268 FR4) accepted both
images of `y15`–`y17` on `aarch64-linux-android30` with
`-fsyntax-only` and `-c`. The added attribute is
`availability(android, introduced=31)`. `llvm-readelf -sW` on the objects
reported the following undefined symbols. [Review fixtures](https://github.com/christopherfretz/slip/tree/0a630a5e70bc7e4149d39e31071816db31729418/crates/slip_cli/tests/zz_review268r2)

| Pin | Pre-image symbol | Post-image symbol | Expected after Slip classifies `AVAILABILITY` and accounts for `EXTERN_WEAK` |
|---|---|---|---|
| `y15`, external function | `GLOBAL _ZN6legacy1aEv` | `WEAK _ZN4acme1aEv` | `not_verified`, `changed legacy::a()` |
| `y16`, external variable | `GLOBAL _ZN6legacy1vE` | `WEAK _ZN4acme1vE` | `not_verified`, `changed legacy::v` |
| `y17`, namespace opening | `GLOBAL _ZN6legacy1aEv` | `GLOBAL _ZN4acme1aEv` | `verified` |

Both images also compile on Linux without an Android deployment target
(`aarch64-linux-gnu`) and on Android API 31
(`aarch64-linux-android31`). All three symbol bindings stay `GLOBAL`
on both sides on those targets ([`evidence/wp268-clang19-target-neighbours.tsv`](evidence/wp268-clang19-target-neighbours.tsv)). The same
file has the target controls for `x16`, `x22`, and `x31`, which
reject the Android post-image and accept both Linux images.

All three `y15`–`y17` probes verified at the current Slip pin.
The independent WP-4306 r1 (`45689b901`) replay produced `not_verified`
with `indeterminate legacy::a()`, `indeterminate legacy::v`, and
`indeterminate legacy`, respectively. Kiln added an `AVAILABILITY`
node (kind 289) at those subjects. All three undefined symbols at r1
remained GLOBAL on both images.

At batch 47 (`d7c6d9446`), direct Kiln front-end and object-emission
replays show the same node kind. Kiln records `EXTERN_WEAK` for the
post-image references in y15 and y16. `Ast::is_weak_imported` changes
from false to true and their undefined bindings change GLOBAL→WEAK.
In y17 the namespace gets availability and the referenced function
stays non-weak with a GLOBAL binding. The y15/y16 pins require their
named `changed` findings after classification. The unaffected y17
control should verify after the availability kind is classified.

The batch 47 Slip build hit the TemplateTables and Ast ABI assertions.
A disposable replay using the existing `slip_digest/unpinned` feature
advanced to an unhandled `QualStep::AnonRecord` in qualification. The
batch 47 evidence therefore comes from Kiln's own records and objects.
Slip's fail-closed `AttrNode/kind` results come from r1.
[Current-pin reviewer probes](https://github.com/christopherfretz/slip/blob/0a630a5e70bc7e4149d39e31071816db31729418/crates/slip_cli/tests/zz_review268r2/logs/probes-head.log)

### Controls at the pin move

Clang accepts both images for `m03` (non-strict future function
definition), `m24` (iOS availability on Android), and `a04` (deprecated
namespace attribute dropped). All three verify at the current Slip pin.
Keep `m03` and `m24` as diagnostic controls with expected `not_verified`
on the pin move. The WP-4306 r1 replay shows an indeterminate
`legacy::a()` for each while `AVAILABILITY` is unclassified. The same
replay shows `a04` flipping to `not_verified` with `indeterminate legacy`.
The `y09` namespace/member-class reorder also compiled in the fresh
Clang run. The current-pin reviewer report had `added acme::T`. The fresh
WP-4306 r1 replay reported `indeterminate acme::T`.
[Clang reviewer controls](https://github.com/christopherfretz/slip/blob/0a630a5e70bc7e4149d39e31071816db31729418/crates/slip_cli/tests/zz_review268r2/logs/clang-all.log)

### WP-268 FR4 neighbours

FR4 crossed the Android `availability` forms with every spelling
(GNU, GNU C++11, Clang C++11, `#pragma clang attribute`), position
(first declaration, redeclaration before and after the use, definition),
entity (function, variable, record, enumerator, namespace) and target
(x86_64 and aarch64, Linux and Android 30). [`evidence/wp268-fr4-neighbours.tsv`](evidence/wp268-fr4-neighbours.tsv) records Clang 19.1.7,
Kiln main `889e6a2a0` and Slip at `d3d1d6964` for each shape.
The 144 `unavailable` and `strict` shapes Clang rejects before the use
are pinned in `crates/slip_cli/tests/verify/wp268_neighbours.rs` (`android_availability_neighbours`, WP-4306); Kiln main
gives the same text for all of them. The 24 non-strict future shapes that
turn the undefined symbol WEAK are pinned as `changed`
(`android_future_weak_import_neighbours`, WP-4306, requires Slip
classification of `AVAILABILITY`). A redeclaration after the use is
accepted by Clang and stays unpinned. The pragma subject sets
`any(function, variable)`, `variable(is_global)` and `record` (`p02`–`p04`)
and the pragma and redeclared weak imports (`p06`, `k09`) are pinned in
`wp268_attributes.rs`.
