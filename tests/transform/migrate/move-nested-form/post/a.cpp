namespace acme::a::b {
constexpr int f() { return 2; }
}
static_assert(acme::a::b::f() == 2);
