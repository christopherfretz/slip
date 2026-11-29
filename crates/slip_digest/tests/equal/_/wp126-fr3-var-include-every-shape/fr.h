#if PART == 1
#ifdef B
  template<class T> requires C<T> friend void N::f1(T);
  template<C T> friend void N::f2(T);
  template<int n> friend class N::X1;
  template<old::I v> friend class N::X2;
  template<class T> friend void N::f3(T) requires C<T>;
#else
  template<class T> requires C<T> friend void f1(T);
  template<C T> friend void f2(T);
  template<int n> friend class X1;
  template<old::I v> friend class X2;
  template<class T> friend void f3(T) requires C<T>;
#endif
#else
#ifdef B
    template<class U> requires C<U> friend class N::X3;
#else
    template<class U> requires C<U> friend class X3;
#endif
#endif
