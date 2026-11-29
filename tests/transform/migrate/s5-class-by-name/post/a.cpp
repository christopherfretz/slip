#include "dep/dep.h"
namespace legacy {
struct Widget {
  int a;
};
} namespace acme {
constexpr int other() { return 5; }
}
static_assert(legacy::Widget{3}.a == 3);
static_assert(acme::other() == 5);
static_assert(acme::Widget{9}.b == 9);
