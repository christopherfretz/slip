namespace acme {
namespace a {
constexpr int m1() { return 1; }
} } namespace legacy { namespace a {
constexpr int s() { return 2; }
} } namespace acme { namespace a {
constexpr int m2() { return 3; }
}
}
static_assert(acme::a::m1() == 1);
static_assert(legacy::a::s() == 2);
static_assert(acme::a::m2() == 3);
