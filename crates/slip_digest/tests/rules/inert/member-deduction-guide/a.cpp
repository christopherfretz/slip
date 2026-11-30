namespace a { namespace detail { int k = 3; } int use() { return detail::k; } }
template <class T> struct O {
  template <class U> struct I { I(U); };
  template <class U> I(U) -> I<U>;
};
int f() { O<int>::I i(2); return 0; }
