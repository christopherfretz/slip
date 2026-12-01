namespace legacy { template <class T> struct Box { T v; }; }
namespace acme {
#define BOP(op) template <class D> constexpr legacy::Box<D> operator op(const legacy::Box<D> &a, const legacy::Box<D> &b) { return legacy::Box<D>{a.v op b.v}; }
BOP(+)
BOP(-)
#undef BOP
}
constexpr bool zz_check_0 = (legacy::Box<int>{3} - legacy::Box<int>{1}).v == 2;
