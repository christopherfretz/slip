namespace other {
struct Stream {
  int n;
};
}
namespace acme {
constexpr int operator<<(other::Stream s, int x) { return s.n + x; }
} namespace legacy {
constexpr int caller() { return other::Stream{1} << 2; }
}
static_assert(legacy::caller() == 3);
