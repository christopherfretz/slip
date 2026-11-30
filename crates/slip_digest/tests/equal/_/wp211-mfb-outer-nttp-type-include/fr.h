#ifdef B
  template<V v> friend struct N::Y;
#else
  template<V v> friend struct Y;
#endif
