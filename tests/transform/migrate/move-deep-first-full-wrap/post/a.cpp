namespace acme {
namespace a {
} } namespace legacy { namespace a {
constexpr int s() { return 1; }
} } namespace acme { namespace a {
constexpr int m() { return 2; }
}
}
static_assert(legacy::a::s() == 1);
static_assert(acme::a::m() == 2);
