namespace other {
struct Out {
  int n;
};
}
namespace legacy {
struct Tag {
  int v;
};
constexpr int manip(Tag t) { return t.v; }
constexpr int manip(Tag t, int k) { return t.v + k; }
constexpr int operator<<(other::Out o, int (*fn)(Tag)) {
  return o.n + fn(Tag{2});
}
}
constexpr int g() { return other::Out{1} << legacy::manip; }
static_assert(g() == 3);
