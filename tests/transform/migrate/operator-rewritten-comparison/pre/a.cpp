namespace legacy {
struct Val {
  int v;
};
constexpr bool operator==(Val a, Val b) { return a.v == b.v; }
}
static_assert(legacy::Val{1} != legacy::Val{2});
