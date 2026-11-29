namespace legacy {
namespace a {
constexpr int s() { return 1; }
constexpr int m() { return 2; }
}
}
static_assert(legacy::a::s() == 1);
static_assert(legacy::a::m() == 2);
