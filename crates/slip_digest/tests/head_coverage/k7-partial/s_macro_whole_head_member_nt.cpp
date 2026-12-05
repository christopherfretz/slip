#define PARTIAL(ty) template <class T, ty *P> struct W<T, int, P> { static constexpr int v = 1; };
struct Host {
template <class T, class Q, void *P> struct W {};
PARTIAL(void_t<typename T::X>)
};
static_assert(Host::W<n::S, int, nullptr>::v == 1);
