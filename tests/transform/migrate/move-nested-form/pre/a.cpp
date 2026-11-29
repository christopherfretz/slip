namespace legacy::a::b {
constexpr int f() { return 2; }
}
static_assert(legacy::a::b::f() == 2);
