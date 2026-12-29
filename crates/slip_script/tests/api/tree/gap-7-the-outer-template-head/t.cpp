template <class T, int A> struct X { template <class U> void m(U); void p(); };
template <class T, int A> template <class U> void X<T, A>::m(U) {}
template <class T, int A> void X<T, A>::p() {}
