#if __cplusplus == 201703L
#define LEAKV(x) x
#endif
template <class T, class Q, void *P> struct W {};
template <class T, void_t<LEAKV(typename T::X)> *P> struct W<T, int, P> { static constexpr int v = 1; };
static_assert(W<n::S, int, nullptr>::v == 1);
#undef LEAKV
#define __cplusplus 202002L
