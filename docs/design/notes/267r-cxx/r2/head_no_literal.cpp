struct B0 { using type = void; static constexpr int value = 0; };
template <class> struct F : B0 {};
template <class...> using void_t = void;
struct Base { struct X { template <class> struct Z : B0 {}; int m; }; static constexpr int k = 0; };
namespace n { struct S : Base {
#ifndef B
  struct X { template <class> struct Z : B0 {}; int m; };
  static constexpr int k = 0;
#else
  struct h { template <class> struct Z : B0 {}; int m; };
  static constexpr int h7 = 0;
#endif
}; }
#define MX(a) a
template <class> struct E1 { using type = int; };
template <class T, class = void, int = 0> struct PL { static constexpr int v = 0; };
template <class T, typename E1<typename T::X>::type N> struct PL<T, void, N> { static constexpr int v = 1;
#ifdef PROOF
 static_assert(!__is_same(typename T::X, Base::X), "binds Base::X");
#endif
};
static_assert(PL<n::S>::v == 1, "selected");
