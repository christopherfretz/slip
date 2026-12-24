# A lookup miss in a failed substitution, beside a template that lost an operator

`before/` is a right program: 7 before and after its owned namespace `legacy` moves to `acme`, with clang++ 19 and g++ 13, at
C++17, C++20 and C++23. `slip verify` refuses it in the closed world:

    r2  unaccounted kiln/spec-row-miss  operands_beside_relaxed

Two templates that have nothing to do with each other are needed for that:

- `legacy::use` (`own.h`) loses `legacy::operator%` from what it finds. Its instantiation selects `other::operator%` in both
  images, so the comparison accepts the change.
- `Trait::test(int)` (`dep/trait.h`) detects a member by an ambiguity: `&Join<T>::name` is ill-formed where `T` has `name`
  too. The substitution fails, and the front end notes two misses for it.

With one of the two taken out, the program is accepted. The rule is `spec/verify.md` §4 step 5, R2: no such miss is waived in
a unit where the comparison accepted a changed template, because "which pattern a miss belongs to is not compared".

The form is in LLVM 19: `ResultHasInvalidateMethod::check(rank<1>)`, `llvm/IR/PassManagerInternal.h` lines 171 and 172. In a
stored comparison of lib/IR it is the only cause left for three units: `Dominators.cpp`, `PassManager.cpp` and
`SafepointIRVerifier.cpp`, one key each, the same key.

## What the record has

`python3 run.py <slip> <new directory>` prints the ends above and the units of the miss. The units, at C++20:

    substitution bindings in deduction of template <class> decltype(pick(&Join<T>::name)) Trait<Has>::test(int)<Has>
    operands template <class> decltype(pick(&Join<T>::name)) Trait::test(int)::<operands>

`kiln -std=c++20 -I . -fsyntax-only -fkiln-dump-written-refs m.cpp`, the same two lines before and after the move:

    spec-miss  trait.h:7:38 spec=Trait::test@trait.h:7:60 frame=discarded-no-key
    spec-miss  trait.h:7:53 spec=Trait::test@trait.h:7:60 frame=discarded-no-key

and the accepted template, before and after (lines shortened):

    own.h:4:44-4:45  operator  '%' def=legacy::operator%@op.h:8:12
    own.h:4:44-4:45  operator  '%' -> other::operator%@op.h:4:12 spec=legacy::use<other::W>@own.h:4:24 how=adl

    own.h:4:44-4:45  operator  '%' -> other::operator%@op.h:4:12 spec=acme::use<other::W>@own.h:4:24 how=adl

## What the rule needs

To decide, the rule needs the pattern that each miss belongs to, and that a miss of one pattern says nothing about the rows
of another. The first is in the record already for this program (`spec=Trait::test`, and the key of the operand unit names the
same template); the front end's specification says that `spec` is the nearest written template, or the translation unit where
no owner can be identified, and only the second kind would have to keep every accepted template of the unit out.
