namespace acme {
constexpr int m() { return 1; }
} namespace legacy {
constexpr int s() { return 2; }
}
static_assert(acme::m() == 1);
static_assert(legacy::s() == 2);
