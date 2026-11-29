#define DEFINE_BOTH(S, M) constexpr int S() { return 1; } constexpr int M() { return 2; }
namespace legacy {
DEFINE_BOTH(stayer, mover)
}
static_assert(legacy::stayer() == 1);
static_assert(legacy::mover() == 2);
