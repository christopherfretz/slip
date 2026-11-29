namespace lib { struct X {};
#ifndef B
int make(X);
#endif
}
template <class T> char make(T);
lib::X x;
_BitInt(sizeof(make(x)) * 8) bi = 0;
template <class T> _BitInt(sizeof(make(x)) * 8) bt(T) { return 0; }
#ifdef PROOF
#ifdef B
static_assert(sizeof(bi) == 1);
#else
static_assert(sizeof(bi) == 4);
#endif
#endif
