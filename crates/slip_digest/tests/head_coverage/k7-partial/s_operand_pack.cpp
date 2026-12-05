#define MX(x) x
template <class Q, void *P, class... T> struct W {};
template <class... T, void_t<MX(typename T::X)...> *P> struct W<int, P, T...> { static constexpr int v = 1; };
static_assert(W<int, nullptr, n::S>::v == 1);
