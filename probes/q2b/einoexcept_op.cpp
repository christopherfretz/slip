namespace lib { struct X {}; }
namespace NA { namespace NB {
template <class T> char make(T);
template <class T> char operator+(T, int);
#ifndef B
int make(lib::X);
int operator+(lib::X, int);
#endif
} }
lib::X x;
#define QQ NA::NB::
#define MK NA::NB::make
template <class T> void g1(T) noexcept(true) {}
template void g1<int>(int) noexcept(sizeof(NA::NB::operator+(x, 1)) >= 1);
#ifdef PROOF
#ifdef B
static_assert(sizeof(NA::NB::operator+(x, 1)) == 1);
#else
static_assert(sizeof(NA::NB::operator+(x, 1)) == 4);
#endif
#endif
