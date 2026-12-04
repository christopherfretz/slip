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

## Size and the migration

**M**: custom attribute clause parser, `AttrKind` + operand representation, and platform/version check in `deprecated.rs`. Does not block Linux desktop/server migrations (`*-linux-gnu`); **is a live wrong-answer (WA) defect on Android targets** (`*-linux-android*`) that Kiln already accepts.

## What Slip does until then

The pins in `crates/slip_cli/tests/verify.rs` require `not_verified`,
exactly one `not_parsed` observer, and a `slip: not_parsed:` diagnostic.

| Kiln work package | Pins | Coverage |
|---|---|---|
| WP-4305 | `a05`, `m06`, `m08` | Added unavailable namespace, strict future API, pragma applied to a namespace |
| WP-4306 | `a01`–`a03`, `sw04` | Reordered namespace attributes, including the C++11 spelling |
| WP-4306 | `m01`, `m02`, `m04`, `m25` | Unavailable or strict future function, obsoleted function with replacement, unavailable class |

WP-4305's namespace guard rejects the pre-images of `a01`–`a03`
and `sw04`; those pins target full availability semantics in WP-4306.
The running controls cover warnings-only `a04` (expected to flip at
WP-4306), non-strict future function `m03`, and iOS-only availability
on Android in `m24`. The original Android and Darwin repros are in
`review-probes/268`; the strict, pragma, member and class shapes are
in `review-probes/268r1`.
