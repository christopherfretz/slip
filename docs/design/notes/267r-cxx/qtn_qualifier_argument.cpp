struct B0 { using type = void; static constexpr int value = 0; };
template <class> struct F : B0 {};
template <template <class> class> struct FT : B0 {};
template <auto> struct W {};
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
template <class...> using void_t = void;
template <class> struct E4 { template <class> struct Z : B0 {}; };
template <class T, class = void> struct PP { static constexpr int v = 0; };
template <class T> struct PP<T, typename E4<typename T::X>::template Z<int>::type> { static constexpr int v = 1;
#ifdef PROOF
 static_assert(!__is_same(typename T::X, Base::X), "binds Base::X");
#endif
};
static_assert(PP<n::S>::v == 1, "the partial is selected");
