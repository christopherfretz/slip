namespace lib { struct X {}; }
namespace NA { namespace NB {
template <class T> char make(T);
#ifndef B
int make(lib::X);
#endif
} }
template <class T> char make(T);
#ifndef B
int make(lib::X);
#endif
lib::X x;
template <int N> struct A1 { int v = N; };
struct S { template <int N> operator A1<N>() const { return {}; } };
int cv() { S s; return s.S::operator A1<sizeof(NA::NB::make(x))>().v; }
#ifdef PROOF
#ifdef B
static_assert(sizeof(NA::NB::make(x)) == 1);
#else
static_assert(sizeof(NA::NB::make(x)) == 4);
#endif
#endif
