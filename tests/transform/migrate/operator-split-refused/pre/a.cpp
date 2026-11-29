namespace other {
struct Stream {
  int n;
};
}
namespace legacy {
constexpr int operator<<(other::Stream s, int x) { return s.n + x; }
constexpr int caller() { return other::Stream{1} << 2; }
}
static_assert(legacy::caller() == 3);
