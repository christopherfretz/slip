namespace other {
struct Stream {
  int v;
};
}
namespace acme {
constexpr int operator<<(other::Stream s, int x) { return s.v + x; }
constexpr int use() { return other::Stream{3} << 4; }
}
static_assert(acme::use() == 7);
