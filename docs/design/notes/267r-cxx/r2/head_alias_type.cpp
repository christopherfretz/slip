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
template <class U> using VP = void_t<typename U::X> *;
template <class T, void *N = nullptr> struct PH { static constexpr int v = 0; };
template <class T, VP<T> P> struct PH<T *, P> { static constexpr int v = 1;
#ifdef PROOF
 static_assert(!__is_same(typename T::X, Base::X), "binds Base::X");
#endif
};
static_assert(PH<n::S *>::v == 1, "selected");
