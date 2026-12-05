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
template <class T, class = void> struct PP { static constexpr int v = 0; };
#define PART(N) template <class T> struct PP<T, void_t<typename T::N>> { static constexpr int v = 1; PRF };
#ifdef PROOF
#define PRF static_assert(!__is_same(typename T::X, Base::X), "binds Base::X");
#else
#define PRF
#endif
PART(X)
static_assert(PP<n::S>::v == 1, "selected");
