struct Base { struct X { int m; }; template <class> struct Z { int m; }; };
namespace n { struct S : Base {
#ifndef B
  struct X { int m; };
#else
  struct h { int m; };
#endif
}; }
#ifdef PROOF
template <class> struct Box;
template <class... U> struct Chk {
    static_assert(((!__is_same(U, Base::X) && !__is_same(U, Box<Base::X>)) && ...), "binds Base::X");
    using type = void;
};
template <class... U> using void_t = typename Chk<U...>::type;
#else
template <class...> using void_t = void;
#endif
template <class O> struct Host {};
template <class O> struct Host<O *> {
template <class T, class Q, void *P> struct W;
};
template <class O> template <class T, class Q, void *P> struct Host<O *>::W {};
template <class O> template <class T, void_t<typename T::X> *P> struct Host<O *>::W<T, int, P> { static constexpr int v = 1; };
static_assert(Host<int *>::W<n::S, int, nullptr>::v == 1);
