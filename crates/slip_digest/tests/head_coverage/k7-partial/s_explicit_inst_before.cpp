#define MX(x) x
template <class T, class Q, void *P> struct W {};
template struct W<int, int, nullptr>;
template <class T, void_t<MX(typename T::X)> *P> struct W<T, int, P> { static constexpr int v = 1; };
static_assert(W<n::S, int, nullptr>::v == 1);
