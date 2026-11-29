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
_BitInt(sizeof(NA::NB::make<lib::X>(x)) * 8) bi = 0;
#ifdef PROOF
#ifdef B
static_assert(sizeof(NA::NB::make<lib::X>(x)) == 1);
#else
static_assert(sizeof(NA::NB::make<lib::X>(x)) == 4);
#endif
#endif
