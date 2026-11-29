namespace acme::a::b {
constexpr int m1() { return 1; }
} namespace legacy::a::b {
constexpr int s() { return 2; }
} namespace acme::a::b {
constexpr int m2() { return 3; }
}
static_assert(acme::a::b::m1() == 1);
static_assert(legacy::a::b::s() == 2);
static_assert(acme::a::b::m2() == 3);
