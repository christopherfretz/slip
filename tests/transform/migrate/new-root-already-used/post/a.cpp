#include "dep/acme.h"
constexpr int helper() { return 1; }
constexpr int shared_val() { return 10; }
namespace legacy {
constexpr int clash(int x) { return x + 1; }
} namespace acme {
constexpr int shared_val() { return 50; }
constexpr int moved() { return ::helper() + 2; }
}
namespace acme {
constexpr int resident() { return ::shared_val() + clash(1); }
}
static_assert(legacy::clash(1) == 2);
static_assert(acme::clash(1) == 101);
static_assert(acme::shared_val() == 50);
static_assert(acme::moved() == 3);
static_assert(acme::resident() == 111);
