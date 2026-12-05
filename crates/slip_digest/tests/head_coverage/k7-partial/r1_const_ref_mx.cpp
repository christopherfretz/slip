#define MX(a) a
void *const g_p = nullptr;
template <class T, class Q, void *const *P> struct W {};
template <class T, void_t<MX(typename T::X)> *const *P> struct W<T, int, P> { static constexpr int v = 1; };
static_assert(W<n::S, int, &g_p>::v == 1);
