#include "side.h"
// WP-214 variant: a braced-init-list argument inside parentheses (a type-void InitListExpr): `v({3, 1})` vs `v(3, 1)`.
namespace std { template<class E> class initializer_list { const E *b; decltype(sizeof 0) n; public: initializer_list(); }; }
struct V { V(int, int); V(std::initializer_list<int>); };
#ifdef B
template<class T> struct S { V v; S() : v({3, 1}) {} };
#else
template<class T> struct S { V v; S() : v(3, 1) {} };
#endif
