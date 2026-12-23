# Two failed attempts the front end does not account for

Each program holds one class template with one partial specialization, which is
matched for a type where it fits and for `int`, where the substitution fails.
Nothing changes between the two images, and verify still cannot say that they
are equal: a unit has a cause. So a right move of any file with such a match is
"published, not verified" at best, and refused when something else in the unit
differs. The same at C++17, C++20 and C++23, at Clang compatibility levels 19 and
22, with `main` at ed4c90c1aa6edffcdd04dc367cbdcb86d94f3029.

| program | in the partial specialization | verify |
|---|---|---|
| `miss_size.cpp` | `dv<T *>()->size` | not verified: `unaccounted kiln/spec-row-miss` on the operands, `substitution/row-miss` on the match that fits, `substitution/unaccounted` on the one that does not |
| `hit_size.cpp` | `(*dv<T *>()).size` | verified |
| `new_pointer.cpp` | `new T(dv<void *>())` | not verified: `error` on the match for `int` |
| `call_pointer.cpp` | `dv<void (*)(T)>()(dv<void *>())` | verified |

Every program returns 1 with Clang 19 and GCC 14.

Reading:

1. **`->` on a pointer that depends on the parameter.** The twin with `*` and
   `.` finds the same member and is recorded, so the member is not the problem.
   The row that says what the written `size` refers to is made for `.` and not
   for `->` in a match (`note_written_spec_miss`, `kiln_sema/src/written_refs_oper.rs`,
   gives the miss). The match that succeeds has the miss too, so it is not about
   failure.
2. **The initializer of a new-expression.** For `int` both substitutions fail at
   the same conversion, `void *` to `int`. In a call the failed attempt is
   recorded. In a new-expression an error node is left in the record of the
   attempt. Verify gives a unit with an error node no reading (`error`), and no
   rule may waive that.

`verify.py <slip> <standard> <file>...` prints the rows.
