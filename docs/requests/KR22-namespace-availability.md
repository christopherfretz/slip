# KR22 — honour `availability(...)` on a namespace as clang does on darwin targets

A request from Slip to Kiln. Status: **draft, not sent** (filed by WP-268 from WP-261's independent review finding N-3, `origin/review-probes/261` at `713ca3fd0`, `cxx/e6.cpp` and `p6-availability-dropped`). Read at Kiln `647e2d61f` (Slip's pin). Darwin targets only; no Slip code change in WP-268.

## The Slip need

On darwin targets (`--target=arm64-apple-macos11`, etc.), clang honours `__attribute__((availability(...)))` on a namespace opening the same way it honours `deprecated` and `unavailable`: a use of the namespace when that opening is the latest warns (`-Wdeprecated-declarations`) for `deprecated=...`, and errors for `obsoleted=...` or `unavailable` (and `-Werror=deprecated-declarations` turns the deprecation warning into an error).

At Kiln `647e2d61f`:
- `kiln_ast::attr::AttrKind` has `DEPRECATED` and `UNAVAILABLE`, but no `AVAILABILITY` variant (`kiln_ast/src/attr.rs`).
- `kiln_sema/src/attr_triage.rs:142` classifies `"availability"` as Class C (`ANALYSIS`, `"diagnostics or static analysis only"`), and `kiln_sema/src/attr_args_table.rs:68` marks its clause `F_CUSTOM` (`0x002`, skipped by the parser).
- Consequently, Kiln attaches no `AttrNode` to the namespace opening (`AttrArena::of_decl(ns)` is empty) and emits neither the deprecation warning nor the unavailability/obsoletion error on darwin targets.

For Slip's verifier (`crates/slip_digest/src/attrs.rs`, WP-261):
- On Linux targets, dropping `__attribute__((availability(macos, ...)))` on a moved namespace opening has no effect in clang (`p6-availability-dropped`), so verifying is right on Linux.
- On darwin targets, dropping or moving `availability(macos, ...)` on a namespace opening can change diagnostics or fail compilation (error on `obsoleted` / `unavailable`, or under `-Werror=deprecated-declarations`), yet Slip sees no node and cannot tell the two images apart (nor does Kiln reject an unavailable/obsoleted post-image as `not_parsed`).

## Reproduction (clang 19.1.7)

Source (`cxx/e6.cpp` from `origin/review-probes/261` at `713ca3fd0`):

```cpp
namespace n { int a(); }
namespace n __attribute__((availability(macos, introduced=10.1, deprecated=10.2))) { int b(); }
int u() { return n::a(); }
```

Command and output with `clang++-19` (Debian clang version 19.1.7):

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

On a Linux target (`clang++-19 -std=c++20 -Wavailability -fsyntax-only e6.cpp`), clang produces no warning and exits 0.

Hard-error variants on `--target=arm64-apple-macos11` (exit status 1 in `clang++-19`):

```cpp
// obsoleted=10.5
namespace n { int a(); }
namespace n __attribute__((availability(macos, introduced=10.1, obsoleted=10.5))) { int b(); }
int u() { return n::a(); }
```

```text
$ clang++-19 --target=arm64-apple-macos11 -std=c++20 -fsyntax-only e6_obsoleted.cpp
e6_obsoleted.cpp:3:19: error: 'n' is unavailable: obsoleted in macOS 10.5
    3 | int u() { return n::a(); }
      |                   ^
e6_obsoleted.cpp:2:11: note: 'n' has been explicitly marked unavailable here
    2 | namespace n __attribute__((availability(macos, introduced=10.1, obsoleted=10.5))) { int b(); }
      |           ^
1 error generated.
```

```cpp
// unavailable
namespace n { int a(); }
namespace n __attribute__((availability(macos, unavailable))) { int b(); }
int u() { return n::a(); }
```

```text
$ clang++-19 --target=arm64-apple-macos11 -std=c++20 -fsyntax-only e6_unavail.cpp
e6_unavail.cpp:3:19: error: 'n' is unavailable: not available on macOS
    3 | int u() { return n::a(); }
      |                   ^
e6_unavail.cpp:2:11: note: 'n' has been explicitly marked unavailable here
    2 | namespace n __attribute__((availability(macos, unavailable))) { int b(); }
      |           ^
1 error generated.
```

## What is asked

1. Parse and represent `__attribute__((availability(...)))` (and `[[clang::availability(...)]]`) as an `AttrKind` on declarations including namespace openings (`act_on_namespace_attrs` in `kiln_sema/src/deprecated.rs`), recording the platform, version bounds (`introduced`, `deprecated`, `obsoleted`), `unavailable` / `strict` flags, and optional message / replacement.
2. On darwin targets, diagnose uses of a namespace whose latest opening carries a matching `availability(...)` attribute as clang does (`-Wdeprecated-declarations` for `deprecated=...`; hard error for `obsoleted=...` or `unavailable`, and under `-Werror=deprecated-declarations`).

## Size and the migration

**M**: custom attribute clause parser, `AttrKind` + operand representation, and darwin version check in `deprecated.rs`. Does not block the Linux namespace migration; matters when verifying darwin/macOS translation units that annotate namespaces with `availability(...)`.

## What Slip does until then

No Slip code or workaround. `crates/slip_digest/src/attrs.rs` documents that Kiln has no `AVAILABILITY` `AttrKind`; when Kiln adds one, Slip's attribute table check will require an explicit decision and until a design places it in class 2 (`AVAILABILITY`), any new `AttrKind` falls into class 3 (per-opening groups, which fails closed).
