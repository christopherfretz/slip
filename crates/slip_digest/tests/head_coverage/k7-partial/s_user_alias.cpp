#define MX(x) x
template <class U> using MyVoid = void_t<U>;
template <class T, class Q, void *P> struct W {};
template <class T, MyVoid<MX(typename T::X)> *P> struct W<T, int, P> { static constexpr int v = 1; };
static_assert(W<n::S, int, nullptr>::v == 1);
