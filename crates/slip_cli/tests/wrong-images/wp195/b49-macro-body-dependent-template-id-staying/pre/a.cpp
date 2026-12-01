namespace legacy { template <class T> struct Box { T v; }; }
namespace legacy {
#define BOP(op) template <class D> constexpr Box<D> operator op(const Box<D> &a, const Box<D> &b) { return Box<D>{a.v op b.v}; }
BOP(+)
BOP(-)
#undef BOP
}
static_assert((legacy::Box<int>{3} - legacy::Box<int>{1}).v == 2);
