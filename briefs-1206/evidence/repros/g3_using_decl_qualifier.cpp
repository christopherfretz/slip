// G3 (NEW): a dependent type inside the nested-name-specifier of a member
// using-declaration (here an inheriting constructor) of a class template has
// no written scope (spec/ast.md 18.9.4, "a dependent type's row lands on the
// occurrence ... the substitution stands for"). On instantiation, Kiln's
// choice for `typename TupleOf<T>::type` falls on the other occurrence (the
// base-specifier's, line 14), notes `spec-miss 14:68 spec=S<int>`,
// and the using-declaration's own occurrence (line 15) gets NO row for S<int>.
// Expected: a row `15:40-15:44  type 'type' -> TupleOf<int>::type spec=S<int>` and no
// spec-miss. Same with `using Base<...>::g;` (a non-constructor member).
// Reduced from LLVM llvm/ADT/STLExtras.h `detail::zip_shortest` (used by
// `llvm::zip`), BalancedPartitioning.cpp.
template <typename T> struct TupleOf { using type = int; };
template <typename D, typename Tup> struct Common { Common(int) {} };
template <typename T> struct S : Common<S<T>, typename TupleOf<T>::type> {
  using Common<S, typename TupleOf<T>::type>::Common;
};
S<int> s(1);
