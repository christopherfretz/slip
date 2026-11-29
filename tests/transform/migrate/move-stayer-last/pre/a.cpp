namespace legacy {
constexpr int m() { return 1; }
constexpr int s() { return 2; }
}
static_assert(legacy::m() == 1);
static_assert(legacy::s() == 2);
