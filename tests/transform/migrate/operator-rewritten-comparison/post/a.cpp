namespace acme {
struct Val {
  int v;
};
constexpr bool operator==(Val a, Val b) { return a.v == b.v; }
}
static_assert(acme::Val{1} != acme::Val{2});
