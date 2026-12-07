// std: c++20
#include "side.h"
// Review probe: the destroyed type's template argument selects a constructor no written name records; side B adds a better one.
// Fails at the PR head: the destructor arm of operands::holder_rows is unreachable (the first match returns for MemberExpr), so the operand unit never scans the destroyed type. The local-variable twin (zz_wp325-control-local-constructor) reports its operand unit.
struct C {
#ifdef B
  constexpr C(int) : v(8) {}
#endif
  constexpr C(long) : v(8) {}
  int v;
};
template<int N> struct X {};
void f(X<8> *p) { p->~X<C(0).v>(); }
