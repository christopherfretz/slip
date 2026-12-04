#define MX(a) a
#define MX2(a) MX(a)
template <class T, class Q, void *P> struct W {};
template <class T, void_t<MX2(typename T::X), MX2(typename T::X)> *P> struct W<T, int, P> { static constexpr int v = 1; };
static_assert(W<n::S, int, nullptr>::v == 1);
