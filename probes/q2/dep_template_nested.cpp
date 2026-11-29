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
template <int N> struct Y { int v = N; };
struct T1 { template <int N> using X = Y<N>; };
template <class T> int dt() { return typename T::template X<sizeof(NA::NB::make(x))>().v; }
int udt = dt<T1>();
#ifdef PROOF
#ifdef B
static_assert(sizeof(NA::NB::make(x)) == 1);
#else
static_assert(sizeof(NA::NB::make(x)) == 4);
#endif
#endif
