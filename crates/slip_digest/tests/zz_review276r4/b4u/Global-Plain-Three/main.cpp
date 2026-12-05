#define MX(x) x
#define MX2(x) MX(x)
#define MX3(x) MX2(x)
template <class T, class Q, void *P> struct W {};
template <class T, void_t<LEAKMX(typename T::X)> *P> struct W<T, int, P> { static constexpr int v = 1; };
static_assert(W<n::S, int, nullptr>::v == 1);
#undef LEAKMX
