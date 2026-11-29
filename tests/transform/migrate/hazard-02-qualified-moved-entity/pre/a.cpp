namespace legacy {
namespace x {
struct T {
  int v;
};
}
}
constexpr int use(legacy::x::T t) { return t.v; }
static_assert(use(legacy::x::T{9}) == 9);
