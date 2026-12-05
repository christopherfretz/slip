#undef __clang_patchlevel__
#define __clang_patchlevel__(x) x
#define MX(x) x
#define MX2(x) MX(x)
template <class T, class Q, void *P> struct W {};
template <class T, void_t<MX2(typename T::X)> *P> struct W<T, int, P> { static constexpr int v = 1; };
static_assert(W<n::S, int, nullptr>::v == 1);
