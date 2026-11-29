constexpr int extern_v = 2;
namespace legacy {
constexpr int x = 7;
constexpr int f() { return x + extern_v; }
}
static_assert(legacy::f() == 9);
