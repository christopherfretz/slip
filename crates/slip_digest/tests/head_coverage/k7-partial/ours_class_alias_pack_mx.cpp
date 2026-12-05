#define WRAP(...) void_t<__VA_ARGS__>
template <class T, class Q, void *P> struct W {};
template <class T, WRAP(typename T::X, typename T::X) *P>
struct W<T, int, P> { static constexpr int v = 1; };
static_assert(W<n::S, int, nullptr>::v == 1);
