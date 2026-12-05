#define MX(a) a
namespace q { namespace r { struct Outer { template <class Q> struct Host {
  template <class T, class Z, void *P> struct W {};
  template <class T, void_t<MX(typename T::X)> *P> struct W<T, int, P> { static constexpr int v = 1; };
}; }; } }
static_assert(q::r::Outer::Host<int>::W<n::S, int, nullptr>::v == 1);
