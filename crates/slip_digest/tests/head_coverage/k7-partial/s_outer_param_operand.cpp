#define MX(x) x
template <class O> struct Host {
template <class T, class Q, void *P> struct W {};
template <class T, void_t<MX(typename O::X)> *P> struct W<T, int, P> { static constexpr int v = 1; };
};
static_assert(Host<n::S>::W<int, int, nullptr>::v == 1);
