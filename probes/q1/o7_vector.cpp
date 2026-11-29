namespace lib { struct X {};
#ifndef B
int make(X);
#endif
}
template <class T> char make(T);
lib::X x;
typedef int v4 __attribute__((vector_size(sizeof(make(x)) * 4)));
v4 gv;
#ifdef PROOF
#ifdef B
static_assert(sizeof(gv) == 4);
#else
static_assert(sizeof(gv) == 16);
#endif
#endif
