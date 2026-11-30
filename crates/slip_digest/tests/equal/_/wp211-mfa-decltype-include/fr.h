#ifdef B
  template<class U, decltype(K) p, Arr<K> *a> friend struct N::X;
#else
  template<class U, decltype(K) p, Arr<K> *a> friend struct X;
#endif
