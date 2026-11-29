namespace lib { struct X {}; }
namespace NA { namespace NB {
template <class T> int make(T);
#ifndef B
int make(lib::X) noexcept;
#endif
} }
template <class T> int make(T);
#ifndef B
int make(lib::X) noexcept;
#endif
lib::X x;
template <class T> struct Wr { T m; };
Wr<int> wv;
void dtor() { wv.~Wr<decltype(NA::NB::make(x))>(); }
#ifdef PROOF
#ifdef B
static_assert(!noexcept(NA::NB::make(x)));
#else
static_assert(noexcept(NA::NB::make(x)));
#endif
#endif
