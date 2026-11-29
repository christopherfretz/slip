namespace other {
struct Out {
  int n;
};
constexpr int manip(int x) { return x + 1; }
constexpr int manip(long x) { return static_cast<int>(x) + 2; }
}
namespace acme {
constexpr int operator<<(other::Out o, int (*fn)(int)) {
  return o.n + fn(2);
}
} namespace legacy {
constexpr int caller() {
  return other::Out{1} << other::manip;
}
}
static_assert(legacy::caller() == 4);
