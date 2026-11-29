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
namespace W { template <class T> struct Wr { T m; }; }
W::Wr<int> wv;
void dtor() { wv.W::Wr<int>::~Wr<decltype(NA::NB::make(x))>(); }
#ifdef PROOF
#ifdef B
static_assert(!noexcept(NA::NB::make(x)));
#else
static_assert(noexcept(NA::NB::make(x)));
#endif
#endif
