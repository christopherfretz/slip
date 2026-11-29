namespace N {
template<int v> struct Y;
template<class V> struct S {
#ifdef B
  template<V v> friend struct N::Y;
#else
  template<V v> friend struct Y;
#endif
};
S<long> s;
}
