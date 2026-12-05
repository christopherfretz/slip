#define MX(a) a
template <class T, class Q> struct W {};
template <class T> requires requires { typename void_t<MX(typename T::X)>; } struct W<T, int> { static constexpr int v = 1; };
static_assert(W<n::S, int>::v == 1);
