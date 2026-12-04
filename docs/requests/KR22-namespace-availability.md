# KR22 — honour `availability(...)` on a namespace as clang does on Android (and darwin) targets

A request from Slip to Kiln. Status: **draft, not sent** (filed by WP-268 from WP-261's independent review finding N-3, `origin/review-probes/261` at `713ca3fd0`, and updated in WP-268 FR1 from WP-268's independent review finding WA-1 / MF-1, `origin/review-probes/268` at `200481f5e`, probes `a01`–`a05` and `d01`–`d04`). Read at Slip's `main` pin **`d3d1d6964`** and verified still present on Kiln `origin/main` **`13dc1ec15`**. No Slip code change in WP-268.

## The Slip need (live wrong-answer danger on Android)

Kiln currently **rejects darwin targets** (`unsupported target 'arm64-apple-macos11'`), so darwin translation units fail closed at `parse`/`declare` today (`review-probes/268` `d01`–`d04`).

The **live wrong-answer danger is Android** (`--target=aarch64-linux-android30`), which Kiln **accepts**. On Android targets, clang honours `__attribute__((availability(android, ...)))` on a namespace opening the same way it honours `deprecated` and `unavailable`: a use of the namespace when that opening is the latest errors for `unavailable` or `obsoleted=...`, and warns (`-Wdeprecated-declarations`, becoming an error under `-Werror=deprecated-declarations`) for `deprecated=...`.

At Slip's `main` pin `d3d1d6964` — and still on Kiln `origin/main` `13dc1ec15`:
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

All three compile cleanly in `pre`, fail with exit 1 in `clang++-19 --target=aarch64-linux-android30` on `post`, and return `verified` in Slip today (pinned as `#[ignore = "KR22: Kiln drops namespace availability"]` in `crates/slip_cli/tests/verify.rs`):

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

1. Parse and represent `__attribute__((availability(...)))` (and `[[clang::availability(...)]]`) as an `AttrKind` on declarations including namespace openings (`act_on_namespace_attrs` in `kiln_sema/src/deprecated.rs`), recording the platform, version bounds (`introduced`, `deprecated`, `obsoleted`), `unavailable` / `strict` flags, and optional message / replacement.
2. On Android targets (currently accepted by Kiln, e.g. `--target=aarch64-linux-android30`) — and on darwin targets once Kiln accepts them — diagnose uses of a namespace whose latest opening carries a matching `availability(...)` attribute as clang does (hard error for `unavailable` or `obsoleted<=target_api`; `-Wdeprecated-declarations` for `deprecated<=target_api`, promoted to an error under `-Werror=deprecated-declarations` / `-Werror`).

## Size and the migration

**M**: custom attribute clause parser, `AttrKind` + operand representation, and platform/version check in `deprecated.rs`. Does not block Linux desktop/server migrations (`*-linux-gnu`); **is a live wrong-answer (WA) defect on Android targets** (`*-linux-android*`) that Kiln already accepts.

## What Slip does until then

No Slip code or fix-up infrastructure. `crates/slip_cli/tests/verify.rs` pins the four Android WA probes (`wp268_fr1_a01_*`, `wp268_fr1_a02_*`, `wp268_fr1_a03_*`, `wp268_fr1_a05_*`) as `#[ignore = "KR22: Kiln drops namespace availability"]` asserting NOT `verified` (verified to fail when run with `--ignored`), plus the warnings-only control (`wp268_fr1_a04_*`). When Kiln adds `AttrKind::AVAILABILITY` and diagnoses Android availability, Slip's attribute table check will require an explicit decision (class 3 by default, failing closed, until a design places it in class 2) and all four ignored tests will pass once un-ignored.
