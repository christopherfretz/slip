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
template <class U> constexpr auto vt = F<U>::value;
template <class T, decltype(sizeof 0) = 0> struct PP { static constexpr int v = 0; };
template <class T> struct PP<T, sizeof(char[1 + vt<typename T::X>]) * 0> { static constexpr int v = 1;
#ifdef PROOF
 static_assert(!__is_same(typename T::X, Base::X), "binds Base::X");
#endif
};
static_assert(PP<n::S>::v == 1, "the partial is selected");
