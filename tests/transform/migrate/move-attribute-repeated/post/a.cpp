namespace [[gnu::visibility("default")]] acme {
constexpr int m1() { return 1; }
} namespace [[gnu::visibility("default")]] legacy {
constexpr int s() { return 2; }
} namespace [[gnu::visibility("default")]] acme {
constexpr int m2() { return 3; }
}
static_assert(acme::m1() == 1);
static_assert(legacy::s() == 2);
static_assert(acme::m2() == 3);
