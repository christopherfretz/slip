namespace lib { struct X {};
#ifndef B
int make(X) noexcept;
#endif
}
template <class T> int make(T);
lib::X x;
template <class T> struct Wr { T m; };
Wr<int> wv;
void dtor() { wv.~Wr<decltype(make(x))>(); }
#ifdef PROOF
#ifdef B
static_assert(!noexcept(make(x)));
#else
static_assert(noexcept(make(x)));
#endif
#endif
