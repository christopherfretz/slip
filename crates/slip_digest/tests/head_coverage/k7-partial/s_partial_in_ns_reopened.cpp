#define MX(x) x
namespace m { template <class T, class Q, void *P> struct W {};
}
namespace m { template <class T, void_t<MX(typename T::X)> *P> struct W<T, int, P> { static constexpr int v = 1; }; }
static_assert(m::W<n::S, int, nullptr>::v == 1);
