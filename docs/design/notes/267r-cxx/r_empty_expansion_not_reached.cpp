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
template <class...> struct L {};
template <class T, class Q, class = void> struct PE { static constexpr int v = 0; };
template <class T, class... Ts> struct PE<T, L<Ts...>, void_t<typename Ts::X...>> { static constexpr int v = 1; };
static_assert(PE<n::S, L<>>::v == 1, "matched with no element: Ts::X is never looked up");
static_assert(PE<n::S, L<n::S>>::v == 1, "matched with one element");
