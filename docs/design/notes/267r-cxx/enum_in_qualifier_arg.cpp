struct B0 { using type = void; static constexpr int value = 0; };
template <class> struct F : B0 {};
template <template <class> class> struct FT : B0 {};
template <auto> struct W {};
struct Base { enum K { k0 }; struct X { template <class> struct Z : B0 {}; int m; }; static constexpr int k = 0; };
namespace n { struct S : Base {
#ifndef B
  struct X { template <class> struct Z : B0 {}; int m; };
  static constexpr int k = 0;
  enum K { k0 };
#else
  struct h { template <class> struct Z : B0 {}; int m; };
  static constexpr int h7 = 0;
  enum h6 { k0 };
#endif
}; }
template <class...> using void_t = void;
template <class T, class = void> struct PP { static constexpr int v = 0; };
template <class T> struct PP<T, typename F<typename T::K>::type> { static constexpr int v = 1;
#ifdef PROOF
 static_assert(!__is_same(typename T::K, Base::K), "binds Base::K");
#endif
};
static_assert(PP<n::S>::v == 1, "the partial is selected");
