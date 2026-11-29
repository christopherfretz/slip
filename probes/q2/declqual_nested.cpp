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
template <int N> struct QS { static const int s; };
template <int N> const int QS<N>::s = 1;
template <> const int QS<sizeof(NA::NB::make(x))>::s = 5;
#ifdef PROOF
#ifdef B
static_assert(sizeof(NA::NB::make(x)) == 1);
#else
static_assert(sizeof(NA::NB::make(x)) == 4);
#endif
#endif
