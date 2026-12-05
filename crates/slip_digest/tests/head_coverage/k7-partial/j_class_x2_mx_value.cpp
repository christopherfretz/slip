#define MX(a) a
template <class T, class Q, void *P> struct W { static constexpr int v = 0; };
template <class T, void_t<MX(typename T::X), MX(typename T::X)> *P> struct W<T, int, P> { static constexpr int v = 1; };
int u = W<n::S, int, nullptr>::v;
