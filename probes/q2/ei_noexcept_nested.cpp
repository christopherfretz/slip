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
template <class T> void g1(T) noexcept(true) {}
template void g1<int>(int) noexcept(sizeof(NA::NB::make(x)) >= 1);
template <class T> struct G6 { void f() noexcept(true) {} };
template void G6<int>::f() noexcept(sizeof(NA::NB::make(x)) >= 1);
#ifdef PROOF
#ifdef B
static_assert(sizeof(NA::NB::make(x)) == 1);
#else
static_assert(sizeof(NA::NB::make(x)) == 4);
#endif
#endif
