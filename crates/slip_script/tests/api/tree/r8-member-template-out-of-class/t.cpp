template <class T> struct X { template <class U> void m(U); template <class U> struct N; };
template <class T> template <class U> void X<T>::m(U u) {}
template <class T> template <class U> struct X<T>::N { int k; };
