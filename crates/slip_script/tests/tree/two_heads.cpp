template<class T> struct X {
  template<class U> void m(U);
  template<class U> struct N;
  template<class U> static int v;
  void p(T);
  struct Q;
};
template<class T> template<class U> void X<T>::m(U) { }
template<class T> template<class U> struct X<T>::N { };
template<class T> template<class U> int X<T>::v = 1;
template<class T> void X<T>::p(T) { }
template<class T> struct X<T>::Q { };
template<> template<class U> void X<int>::m(U) { }
template<> template<> void X<char>::m(int) { }
