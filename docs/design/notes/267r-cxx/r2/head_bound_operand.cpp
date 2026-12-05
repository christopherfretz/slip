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
template <class T, auto N = nullptr> struct PH { static constexpr int v = 0; };
template <class T, const char (*P)[sizeof(typename T::X)]> struct PH<T *, P> { static constexpr int v = 1;
#ifdef PROOF
 static_assert(!__is_same(typename T::X, Base::X), "binds Base::X");
#endif
};
static_assert(PH<n::S *, (const char (*)[4])nullptr>::v == 1, "selected");
