// std: c++20
#include "side.h"
// §4.4 "Spellings", rule 11: `using enum` naming an enumeration through a qualifier that holds an instantiation-dependent operand, in a body, a generic lambda, a class template and a member template: Kiln keeps the qualifier (`Ast::decl_qualifier`), so the function its operand finds is a definite difference.
template<int N> struct Bq { enum E { E1 = 1 }; };
struct X {};
int f(int); int h(X);
#ifdef B
#define OP h
#else
#define OP f
#endif
template<class T> int g(T t) { using enum Bq<sizeof(sizeof(OP(t)))>::E; return E1; }
void k() { auto l = [](auto t) { using enum Bq<sizeof(sizeof(OP(t)))>::E; return int(E1); }; (void)l; }
template<class T> struct S { using enum Bq<sizeof(sizeof(OP(T())))>::E; };
struct M { template<class T> void m() { using enum Bq<sizeof(sizeof(OP(T())))>::E; } };
