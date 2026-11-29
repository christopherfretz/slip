#include "dep/dep.h"
namespace acme {
struct Point {
  int x;
  int y;
};
constexpr int make() {
  Point p{.x = 3, .y = 4};
  return p.x + p.y;
}
}
static_assert(acme::make() == 7);
static_assert(acme::Point{.x = 1, .y = 2}.x == 1);
