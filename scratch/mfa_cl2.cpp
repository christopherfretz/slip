namespace N {
template<class U = int> class X;
struct S {
  template<class U = int> friend class X;
};
}
