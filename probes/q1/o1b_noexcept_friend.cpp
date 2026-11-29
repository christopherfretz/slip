namespace lib { struct X {};
#ifndef B
int make(X);
#endif
}
template <class T> char make(T);
lib::X x;
template <class T> void ftn(T) noexcept(true) {}
struct FN { friend void ftn<int>(int) noexcept(sizeof(make(x)) >= 1); };
#ifdef PROOF
#ifdef B
static_assert(sizeof(make(x)) == 1);
#else
static_assert(sizeof(make(x)) == 4);
#endif
#endif
