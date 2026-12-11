namespace legacy {
template <class T> struct Traits {
  static constexpr int v = 0;
};
template <> struct Traits<int> {
  static constexpr int v = 1;
};
namespace sys {
constexpr int keep() { return 2; }
constexpr int go() { return keep() + Traits<int>::v; }
}
}
static_assert(legacy::sys::go() == 3);
