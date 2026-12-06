# WP-4710 retained lookup across W1 wraps

`pre/` is a two-file reduction of the retained `VirtualFileSystem.cpp`
declarator. `post/` is the exact image emitted by Slip `b13125040` at
Kiln `c6788b772`. `SLIP_HARNESS=1 slip migrate run --from legacy --to
mason -j 1` with both files owned and `policy` ends `refusal_free` in one
round with two movers, two stayers, two wraps and two changed files.
The stored edit set records these original file byte offsets.

| File | Offset | Anchor and side | Insertion |
| --- | ---: | --- | --- |
| `lookup.h` | 103 | Before `int`, rank 0 | `} namespace legacy {` |
| `lookup.h` | 128 | After `}`, rank 0 | `} namespace mason {` |
| `lookup.h` | 172 | Before `Box`, rank 0 | `}} namespace legacy { namespace vfs {` |
| `lookup.h` | 185 | After `;`, rank 0 | `}} namespace mason { namespace vfs {` |
| `main.cpp` | 43 | After `;`, rank 2 | `using namespace ::mason;` |

W1 replaces `lookup.h[66..72)` with `mason`. The original root's body
is `[74,188)`, tiled as follows. The nested `vfs` opening starts at
129, its `{` is at 143 and its `}` at 186.

| Root body slice | Side | Declaration and lexical path in the image |
| --- | --- | --- |
| `[74,103)` | Moved | `mason::outside` |
| `[103,128)` | Retained | `legacy::stays` |
| `[128,172)` | Moved | `mason::vfs::moving` |
| `[172,185)` | Retained | `legacy::vfs::f` declaration |
| `[185,188)` | Moved | Empty `mason::vfs` reopening through the original `vfs` close |

Both nested namespace entities are visible after the paired directive.
The retained `f` still has one declaration in `legacy::vfs`. A whole
opening projection cannot describe that distribution. Selecting the root
moves its `f` as well. Leaving the root unselected leaves no `mason::vfs`
in that opening to compete at the short spelling.

With Clang 19 and `-std=c++17`, `pre/main.cpp` builds and runs with exit
0. The exact Slip image rejects at `post/main.cpp:4`. These alternatives
replace only its line 4 declarator, leaving the emitted header, both
directives and the reference in `main` as written.

| Form | Required query answer and Clang 19 result |
| --- | --- |
| `Box<int> vfs::f()` | Refuse the short qualifier. `vfs` is ambiguous between `legacy::vfs` and `mason::vfs`. |
| `Box<int> ::legacy::vfs::f()` | Refuse `QualifierGlues`. Clang reports no member `legacy` in `Box<int>`. This is the emitted image. |
| `Box<int> legacy::vfs::f()` | Admit if exact-site lookup confirms it names the retained `legacy::vfs::f`. Builds and runs with exit 0. |
| `Box<int> (::legacy::vfs::f)()` | Admit the parenthesized rooted form with the same binding. Builds and runs with exit 0. |
| `auto ::legacy::vfs::f() -> Box<int>` | Admit the trailing return when `Box<int>` keeps its binding at the new site. Builds and runs with exit 0. |
| `::legacy::vfs::f()` in `main` | Retains the original `f` binding after the paired directive. The three accepted images call it and return 0. |

A fresh `slip parse` on the pre-image followed by `slip verify --root
<pre> --post <candidate>` used the same `migrate run` DECL for all
five candidates. Verify rejects the two Clang errors and accepts the
full unrooted, parenthesized and trailing-return images.

Run `./check.sh` here to replay those Clang 19 outcomes. The check uses
the original and emitted images and makes each candidate in a temporary
copy.

## Typed query at the merged Kiln pin

Kiln main `8ec2e6ed397ef24fdb78878f2ea58d03a4449b4e` contains both
WP-4694 and WP-4697. `typed.rs.txt` runs with C++17 and
`-fclang-compat=19`. It adds a separate, wholly moved `other_mover`
opening so `mason` exists in both projections. Both sessions admit the
added directive at `main.cpp` byte 43.

| Requested declarator | Omit the mixed opening | Select the mixed opening |
| --- | --- | --- |
| Keep `vfs::f` | `Ok([])` | `NoEvidence` |
| Bare rooted `::legacy::vfs::f` | `QualifierGlues` | `QualifierGlues` |
| Full unrooted `legacy::vfs::f` | `Ok([legacy, vfs])` | `NoEvidence` |
| Parenthesized rooted | `Ok([legacy, vfs])` | `NoEvidence` |
| Trailing return | `Ok([legacy, vfs])` | `NoEvidence` |

The three accepted edits cover the declarator-id `[53,59)`. The
trailing-return form also moves the return type `[44,52)` to offset 61.
In the actual split image, Clang rejects the short name as ambiguous.
Omitting the mixed opening leaves `mason::vfs` absent from that opening,
so the short name passes under the supplied projection. Selecting it
moves the retained declaration of `f` too. Neither input represents
W1's split. Adding the wholly moved marker to the Clang inputs gives
the same two errors and three successful executions as the original
fixture.

In a fresh checkout of this probe branch, run the asserted Rust replay
with the merged Kiln pin in the submodule.

```sh
git submodule update --init kiln
git -C kiln fetch origin main
git -C kiln switch --detach 8ec2e6ed397ef24fdb78878f2ea58d03a4449b4e
cat review-probes/wp-4710/typed.rs.txt >> crates/slip_kiln/tests/openings.rs
cargo test -p slip_kiln --test openings wp4710_whole_openings_do_not_project_retained_w1_segments -- --exact
```

## A paired directive at a wrap boundary

`same-offset/` contains a second real Slip run at the same pin. The
`using namespace legacy::vfs;` in the original root is immediately
followed by the retained `int read()` without whitespace. Its `;`
ends at byte 120, where the first token of `read` begins. EDTS has
both insertions at that byte.

| Side and rank | Insertion |
| --- | --- |
| After, 2 | `using namespace ::mason::vfs;` |
| Before, 0 | `} namespace legacy {` |

Slip writes After before Before. The paired directive belongs to
`mason`, the namespace before the wrap lead. The new `legacy`
opening starts with `read`. Clang 19 builds both original and emitted
images and they exit 0. Slip verifies the emitted image using the
same run's DECL. The projection needs the actual ordering if it
accepts an added directive at a wrap boundary.
