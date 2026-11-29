#include "dep/dep.h"
constexpr int helper() { return 1; }
namespace legacy {
struct Clash {
  int a;
};
} namespace acme {
constexpr int g() { return ::helper(); }
}
static_assert(legacy::Clash{3}.a == 3);
static_assert(acme::g() == 1);
