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
template <class T, class U> concept C = sizeof(U) >= 1;
C<decltype(NA::NB::make(x))> auto v = 1;
C<decltype(NA::NB::make(x))> auto g() { return 1; }
#ifdef PROOF
#ifdef B
static_assert(sizeof(NA::NB::make(x)) == 1);
#else
static_assert(sizeof(NA::NB::make(x)) == 4);
#endif
#endif
