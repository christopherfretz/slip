template <class T, class Q, void *P> struct W {};
#ifdef B
template <class T, void_t<B(typename T::X)> *P> struct W<T, int, P> { static constexpr int v = 1; };
#undef B
#define B 1
#else
template <class T, void_t<typename T::X> *P> struct W<T, int, P> { static constexpr int v = 1; };
#endif
static_assert(W<n::S, int, nullptr>::v == 1);
