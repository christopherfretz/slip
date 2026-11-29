constexpr int helper() { return 1; }
namespace legacy {
constexpr int helper() { return 2; }
}
namespace acme {
constexpr int resident() { return helper(); }
}
static_assert(acme::resident() == 1);
static_assert(legacy::helper() == 2);
