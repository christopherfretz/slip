#define DEFINE_STAYER() constexpr int stayer() { return 9; }
namespace acme {
constexpr int m1() { return 1; }
} namespace legacy {
DEFINE_STAYER()
} namespace acme {
constexpr int m2() { return 2; }
}
static_assert(acme::m1() == 1);
static_assert(legacy::stayer() == 9);
static_assert(acme::m2() == 2);
