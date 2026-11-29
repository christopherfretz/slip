namespace N {
template<class V> struct S {
#ifdef B
  template<class U, template<class> class TT> requires (sizeof(U) > 0) friend class N::X;
#else
  template<class U, template<class> class TT> requires (sizeof(U) > 0) friend class X;
#endif
};
}
