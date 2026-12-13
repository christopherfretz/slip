# Exact-site lookup when a different opening refuses the split

Slip `ce69214f1c3226a3f78bea49579efeb5bcf0fc9a`, Kiln
`9ab0b8f27ce86624ba9a16af58cf0e47ecfff562`.

This reduces `wp387_family_split_holder_defers_a_pair_refusal` in
`crates/slip_cli/tests/migrate_run/wp387_head_sites.rs` to its namespace
layout and two written directives. The independent macro family and
unrelated declarations are omitted. Both inputs pass Clang 19
`-std=c++20 -pedantic-errors -fsyntax-only`.

`dep/keep.h` is the retained dependency. The exact split request is
`NamespaceLookupAt::with_split_segments(ast, sm, segments, acme, &[])`,
where `segments` contains the entire root openings at `own.h+35` and
`main.cpp+63`, both `Moved` with `start: None, end: None`. The query is
`split_directive_respelling(directive, &[legacy], false)` for the written
`using namespace legacy;` at `main.cpp+33`. `main.cpp` is the name the
probe assigns each input TU. The report uses zero-based byte offsets.

| Input | Complete split view | Exact old nomination |
| --- | --- | --- |
| `omitted-inline.cpp` | `Unanswerable(DeclId(81))` at `main.cpp+82` | No projected view |
| `explicit-inline.cpp` | Accepted | `Some(Real(DeclId(70)))` |

In the first input, the lexical parent of the late `namespace sys`
reopening is `legacy`, while its semantic parent is `legacy::v1`. The
constructor rejects that mismatch in `OpeningSplit::with_segments`.
Dropping the late root from the raw AST request still refuses because
the constructor walks its nested `NamespaceDef` records. Leaving the
late root in `edited_openings` while dropping its segment from
`RequalSession::with_split_segments` separately returns `UnsupportedForm`
for that opening.

The as-written lookup at `main.cpp+33` finds the original `legacy` in
both inputs. Its canonical declaration is the unchanged `dep/keep.h`
opening, which precedes the directive in TU order. The late reopening
starts after both directives. The explicit-inline control certifies
that this old nomination survives the split and that the rooted new
nomination `::acme` resolves. The second written directive also resolves
to retained `legacy::v1::sys` in the control.

The missing operation is an exact-site projected answer when sufficient
evidence exists at the queried site and a disjoint opening refuses or its
edit placement is unknown. The query needs to remain unanswerable when an
unknown opening or prior import can affect the result. Existing AST
queries separately provide the as-written binding and TU order. Slip
checks coverage before invoking the split driver.

## Replay

From the repository root with its Rust toolchain and the pinned Kiln
submodule available:

```sh
probe=evidence/190-kiln-partial-projection
scratch=$(mktemp -d)
export KILN_RESOURCE_DIR="$PWD/kiln/resource"
cargo build -p slip_kiln --target-dir "$scratch/target"
deps="$scratch/target/debug/deps"
set -- "$deps"/libslip_kiln-*.rlib
test "$#" -eq 1
rustc --edition 2024 -L "dependency=$deps" --extern "slip_kiln=$1" \
  "$probe/probe.rs" -o "$scratch/probe"
"$scratch/probe" > "$scratch/result.txt"
diff -u "$probe/result.txt" "$scratch/result.txt"
clang++-19 -std=c++20 -pedantic-errors -fsyntax-only \
  "$probe/omitted-inline.cpp" "$probe/explicit-inline.cpp"
```
