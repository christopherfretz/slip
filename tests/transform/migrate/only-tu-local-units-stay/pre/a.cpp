namespace legacy {
namespace {
constexpr int helper() { return 1; }
}
static constexpr int twice(int x) { return 2 * x; }
constexpr int seed() { return twice(helper()); }
}
namespace legacy {
constexpr int api() { return seed() + 1; }
}
static_assert(legacy::api() == 3);
int main() { return 0; }
