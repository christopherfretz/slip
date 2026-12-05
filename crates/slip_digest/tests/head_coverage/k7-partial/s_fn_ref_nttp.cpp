#define MX(x) x
void fref(void *) {}
template <class T, class Q, auto &F> struct W {};
template <class T, void (&F)(void_t<MX(typename T::X)> *)> struct W<T, int, F> { static constexpr int v = 1; };
static_assert(W<n::S, int, fref>::v == 1);
