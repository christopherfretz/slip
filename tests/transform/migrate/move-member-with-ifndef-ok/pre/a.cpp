namespace legacy {
constexpr int m1() { return 1; }
struct WithGuard {
#ifndef NDEBUG
  static constexpr int debug = 1;
#endif
  static constexpr int v = 2;
};
constexpr int m2() { return 3; }
}
static_assert(legacy::m1() == 1);
static_assert(legacy::WithGuard::v == 2);
static_assert(legacy::m2() == 3);
