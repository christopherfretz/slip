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

So the trigger is a block-scope typedef or alias whose type is a GNU vector
type (`__vector_size__`); a block-scope typedef of a plain type, and a local
class or struct, are keyed.

## Run

    ./run.sh <path to the slip binary> min.cpp

`run.sh` writes a one-command compilation database for the file in a scratch
directory and runs `slip rename --from llvm::PowerOf2Ceil --to powerOf2Ceil`
over it with `--report`.

## After this refusal

In `min.cpp` and `packed-struct.cpp` the key/local group is the only finding,
so nothing else refuses after it (inference from the report: no other finding
or group). We did not build a mutant to confirm.
