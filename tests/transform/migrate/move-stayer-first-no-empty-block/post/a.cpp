namespace legacy {
constexpr int s() { return 1; }
} namespace acme {
constexpr int m() { return 2; }
}
static_assert(legacy::s() == 1);
static_assert(acme::m() == 2);
