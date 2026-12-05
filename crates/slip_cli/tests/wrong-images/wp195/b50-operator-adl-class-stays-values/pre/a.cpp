namespace legacy { template <class T> struct Box { T v; }; }
template <class T> constexpr T operator-(T, T) { return T{0}; }
namespace legacy { template <class D> constexpr Box<D> operator-(const Box<D> &a, const Box<D> &b) { return Box<D>{a.v - b.v}; } }
constexpr int k() { return (legacy::Box<int>{3} - legacy::Box<int>{1}).v; }
constexpr bool zz_check_0 = k() == 2;
