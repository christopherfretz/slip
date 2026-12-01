#ifdef B
  template<class U> requires D<U> friend class N::X;
#else
  template<class U> requires C<U> friend class N::X;
#endif
