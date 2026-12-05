#define MX(x) x
template <class T, class Q, void *P> struct W {};
template <class A, class T, void_t<MX(typename T::X)> *P> struct W<A *, T, P> { static constexpr int v = 1; };
static_assert(W<int *, n::S, nullptr>::v == 1);
