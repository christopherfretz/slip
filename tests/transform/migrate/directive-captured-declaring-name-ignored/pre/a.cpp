#include "use.h"
struct Box {
  int val;
};
constexpr int check() {
  Box b{4};
  return b.val + sum();
}
static_assert(check() == 7);
