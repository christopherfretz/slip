# `unaccounted key/local` on a block-scope vector typedef

Source: the one command still not accepted in the LLVM-wide rename
`llvm::PowerOf2Ceil -> powerOf2Ceil` (`--expect verified_by_outcome`) at this
branch's Slip and Kiln pins, on an x86_64 host: `clang/lib/Lex/Lexer.cpp`.
Rule r2, cause `unaccounted key/local`, kind `operands`, 4 keys. The 4 keys
are the `<operands>` of four functions in Kiln's resource header
`xmmintrin.h`, which Lexer.cpp includes on x86 only:

| key (first 12) | entity | resource header line |
|---|---|---|
| e0da96c71a9c | `_mm_loadh_pi(...)::<operands>` | xmmintrin.h:1739 |
| 6a79a44aaa67 | `_mm_loadl_pi(...)::<operands>` | xmmintrin.h:1766 |
| b6f270ef8e33 | `_mm_storeh_pi(...)::<operands>` | xmmintrin.h:2035 |
| 3a239b351432 | `_mm_storel_pi(...)::<operands>` | xmmintrin.h:2056 |

Each of those functions declares a block-scope GNU vector typedef
(`typedef float __mm_loadh_pi_v2f32 __attribute__((__vector_size__(8)));`)
and a local packed struct using it. In all four the pre and post key digests
are equal; the group is not accepted only because the local entity has no key.

## Reduced

`min.cpp` (6 lines) gives the same verdict: one observer, `mismatch`,
`tier not_accepted`, `not_waived: r2 unaccounted key/local operands, 1 key`,
finding `f()::<operands>` at line 2. A rename that merely edits the
translation unit is enough: `min.cpp` has no call of the renamed function.

- `packed-struct.cpp`: the header's shape (vector typedef + local packed
  `__may_alias__` struct + cast): same verdict.
- `control-plain-typedef.cpp`: the same with `typedef float F;`: strict.
- `control-namespace-scope.cpp`: the vector typedef at namespace scope: strict.
- A `using v2f = float __attribute__((__vector_size__(8)));` alias declaration
  at block scope gives the same verdict as the typedef.

The vector typedef is not the trigger on its own, though; see the next section.

## The rule

The shapes that fail have two things in a function's body: any slot whose
value Kiln keeps only as computed (a vector's count, a `_BitInt` width,
anywhere in the function), and any written name that refers to a
block-scope typedef. The typedef does not have to be a vector type.

| file | result |
|---|---|
| `min.cpp` (`v2f b;`) | fail: r2 key/local operands |
| `packed-struct.cpp` | fail: r2 key/local operands |
| `ext-vector-typedef.cpp` (`ext_vector_type(2)`) | fail: r2 key/local operands |
| `folded-vector-var-plain-typedef.cpp` (`typedef int I; I i;` + a vector variable) | fail: r2 key/local operands |
| `folded-bitint-plain-typedef.cpp` (`typedef int I; I i;` + a `_BitInt(8)` variable) | fail: r2 key/local operands |
| `control-plain-typedef.cpp` | pass (strict) |
| `control-namespace-scope.cpp` | pass (strict) |
| `control-array-typedef.cpp` (`typedef int A[3]; A a;`) | pass (strict): a written size expression held by a block-scope typedef does not trigger it |
| `control-vector-typedef-unused.cpp` (vector typedef, never named) | pass (strict) |
| `control-vector-var-no-typedef.cpp` (vector variable, no typedef) | pass (strict) |
| `aligned-typedef.cpp` (`typedef int I __attribute__((aligned(8))); I a;`) | fail, but differently: r1 key/local, kind `indeterminate`, on `f()` itself. Not traced. |

In the failing shapes, `f()::<operands>` is byte-identical: operands count 1,
one written name at site 9, then the local entity's missing key.

The path through the digest (`crates/slip_digest/src`):

1. `operands/slots.rs` (`TypeView::Vector`, likewise `BitInt`) always gives
   `Slot::Folded`. Kiln keeps the count only as a computed value, on the
   canonical node too, and the canonical vector type names no declaration.
2. `operands.rs` `consume`: `Slot::Folded(_)` sets the unit's `folded`.
3. `operands.rs` `Triggers::of`: `folded` is trigger T3, "every entry of
   the unit".
4. `operands.rs` `decide`: each row that no join takes (a `Type` row, here
   the written name of the local typedef) is written at site 9 (`write_row`).
5. `operands.rs` `write_name_entry` writes the row's entity with `write_ref`.
6. `keys.rs`: a local entity that is not a closure member and not a local
   class or enumeration has no key: `Scope::Bad(LOCAL_ENTITY)`, `key/local`.
   The `self_contained` skip in step 5 covers `UndeclaredLocal` only.

Without a folded slot in the function, the same row has no trigger and is not
written, so a plain local typedef passes.

## Run

    ./run.sh <path to the slip binary> min.cpp

`run.sh` writes a one-command compilation database for the file in a scratch
directory and runs `slip rename --from llvm::PowerOf2Ceil --to powerOf2Ceil`
over it with `--report`.

## After this refusal

In `min.cpp` and `packed-struct.cpp` the key/local group is the only finding,
so nothing else refuses after it (inference from the report: no other finding
or group). We did not build a mutant to confirm.
