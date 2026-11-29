namespace legacy {
inline namespace v1 {
constexpr int m1() { return 1; }
constexpr int s() { return 2; }
constexpr int m2() { return 3; }
}
}
static_assert(legacy::m1() == 1);
static_assert(legacy::s() == 2);
static_assert(legacy::m2() == 3);
