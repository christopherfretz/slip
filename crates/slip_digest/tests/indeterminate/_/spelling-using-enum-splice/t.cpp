// std: c++26
// args: -freflection
#include "side.h"
// §4.4 "Spellings", rule 11: a `using enum` in a templated body whose operand is a splice: Kiln keeps the enumeration, and neither a qualifier nor a `using-decl` row, so the operand unit is indeterminate (`spelling/using-enum`) rather than equal.
template<int N> struct Bq { enum E { E1 = 1 }; };
struct X {};
int f(int); int h(X);
#ifdef B
template<class T> int g(T t) { using enum [: ^^Bq<sizeof(sizeof(h(t)))>::E :]; return E1; }
#else
template<class T> int g(T t) { using enum [: ^^Bq<sizeof(sizeof(f(t)))>::E :]; return E1; }
#endif
