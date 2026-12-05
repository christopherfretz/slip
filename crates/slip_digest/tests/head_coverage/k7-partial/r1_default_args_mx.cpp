#define MX(a) a
template <class T, class Q = int, void *P = nullptr> struct W {};
template <class T, void_t<MX(typename T::X)> *P> struct W<T, int, P> { static constexpr int v = 1; };
static_assert(W<n::S>::v == 1);
