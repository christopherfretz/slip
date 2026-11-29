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
typedef int v4 __attribute__((vector_size(sizeof(NA::NB::make<lib::X>(x)) * 4)));
v4 gv;
#ifdef PROOF
#ifdef B
static_assert(sizeof(NA::NB::make<lib::X>(x)) == 1);
#else
static_assert(sizeof(NA::NB::make<lib::X>(x)) == 4);
#endif
#endif
