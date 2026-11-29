#define FLAG 1
namespace legacy {
constexpr int m1() { return 0; }
constexpr int s() {
#if FLAG
  return 1;
}
#else
  return 2;
}
#endif
constexpr int m2() { return 3; }
}
static_assert(legacy::m1() == 0);
static_assert(legacy::s() == 1);
static_assert(legacy::m2() == 3);
