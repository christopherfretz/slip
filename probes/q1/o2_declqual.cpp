namespace lib { struct X {};
#ifndef B
int make(X);
#endif
}
template <class T> char make(T);
lib::X x;
template <int N> struct Q { static const int s; };
template <int N> const int Q<N>::s = 1;
template <> const int Q<sizeof(make(x))>::s = 5;
#ifdef PROOF
#ifdef B
static_assert(Q<1>::s == 5 && Q<4>::s == 1);
#else
static_assert(Q<4>::s == 5 && Q<1>::s == 1);
#endif
#endif
