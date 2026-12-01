namespace legacy { template <class T> struct Box { T v; }; }
template <class T> constexpr T operator-(T, T) { return T{0}; }
namespace acme { template <class D> constexpr legacy::Box<D> operator-(const legacy::Box<D> &a, const legacy::Box<D> &b) { return legacy::Box<D>{a.v - b.v}; } }
constexpr int k() { return (legacy::Box<int>{3} - legacy::Box<int>{1}).v; }
constexpr bool zz_check_0 = k() == 2;
