// Kiln repro: a binary fold over ->* whose pattern (X T::*) and init (T*)
// cannot overload records no definition-context operator->* set (WP-3717),
// but the intermediate p->*m1 is a class D, so the second ->* is a user
// operator->*. clang-19: 1 error (not visible at the definition, not found by ADL).
struct D { int v; };
struct C { D d; int i; };
namespace lib {
template <class T, class... X> auto f(T* p, X T::*... m) { return (p ->* ... ->* m); }
int operator->*(D&, int C::*);  // after the template
}
int use() { C c; return lib::f(&c, &C::d, &C::i); }
