#include "dep/dep.h"
namespace acme {
struct Widget {
  int a;
};
constexpr int other() { return 5; }
}
static_assert(acme::Widget{3}.a == 3);
static_assert(acme::other() == 5);
static_assert(acme::Widget{9}.b == 9);
