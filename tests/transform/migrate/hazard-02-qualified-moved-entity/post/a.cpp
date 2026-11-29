namespace acme {
namespace x {
struct T {
  int v;
};
}
}
constexpr int use(acme::x::T t) { return t.v; }
static_assert(use(acme::x::T{9}) == 9);
