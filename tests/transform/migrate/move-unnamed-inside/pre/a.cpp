namespace legacy {
namespace {
constexpr int helper() { return 5; }
}
constexpr int use() { return helper(); }
}
static_assert(legacy::use() == 5);
