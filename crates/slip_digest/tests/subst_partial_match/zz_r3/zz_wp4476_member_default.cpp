struct Base { struct X {}; };
namespace n { struct S : Base {
#ifndef B
  struct X {};
#else
  struct h {};
#endif
}; }
template <class...> using void_t = void;
template <class T> struct O {
  template <class U, class W = typename T::template R<typename U::X>> struct I { using type = void; using w = W; };
};
struct Tq { template <class V> struct R { using v = V; }; };
template <class T, class = void> struct PP { static constexpr int v = 0; };
template <class T> struct PP<T, typename O<Tq>::template I<T>::type> { static constexpr int v = 1;
#ifdef PROOF
  static_assert(!__is_same(typename O<Tq>::template I<T>::w::v, Base::X), "binds Base::X");
#endif
};
static_assert(PP<n::S>::v == 1, "selected");
