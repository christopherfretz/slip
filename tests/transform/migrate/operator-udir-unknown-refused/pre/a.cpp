namespace other {
struct P {
  int v;
};
}
namespace legacy {
namespace ops {
constexpr bool operator==(other::P a, other::P b) { return a.v == b.v; }
}
using namespace ops;
struct Box {
  int k;
  constexpr bool operator==(const Box &o) const { return k == o.k; }
  constexpr bool check(other::P a, other::P b) const { return a == b; }
};
}
static_assert(legacy::Box{1}.check(other::P{3}, other::P{3}));
static_assert(legacy::Box{1} == legacy::Box{1});
