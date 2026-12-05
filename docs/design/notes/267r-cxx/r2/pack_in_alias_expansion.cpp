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
template <class...> struct L {};
template <class... U> using VX = void_t<typename U::X...>;
template <class T, class = void> struct PV { static constexpr int v = 0; };
template <class... Ts> struct PV<L<Ts...>, VX<Ts...>> { static constexpr int v = 1;
#ifdef PROOF
 static_assert((!__is_same(typename Ts::X, Base::X) || ...), "binds Base::X");
#endif
};
static_assert(PV<L<Base, n::S>>::v == 1, "selected");
