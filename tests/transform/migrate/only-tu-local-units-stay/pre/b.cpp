namespace legacy {
namespace {
constexpr int helper() { return 10; }
}
constexpr int other() { return helper(); }
}
static_assert(legacy::other() == 10);
