namespace lib { struct X {};
#ifndef B
int make(X);
#endif
}
template <class T> char make(T);
lib::X x;
template <class T, class U> concept C = sizeof(U) >= 1;
C<decltype(make(x))> auto v = 1;
C<decltype(make(x))> auto g() { return 1; }
#ifdef PROOF
#ifdef B
static_assert(__is_same(decltype(make(x)), char));
#else
static_assert(__is_same(decltype(make(x)), int));
#endif
#endif
