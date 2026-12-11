namespace legacy {
namespace {
constexpr int helper() { return 1; }
}
static constexpr int twice(int x) { return 2 * x; }
constexpr int seed() { return twice(helper()); }
}
namespace acme {
constexpr int api() { return ::legacy::seed() + 1; }
}
static_assert(acme::api() == 3);
int main() { return 0; }
