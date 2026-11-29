#include "dep/dep.h"
namespace legacy {
struct Point {
  int x;
  int y;
};
constexpr int make() {
  Point p{.x = 3, .y = 4};
  return p.x + p.y;
}
}
static_assert(legacy::make() == 7);
static_assert(legacy::Point{.x = 1, .y = 2}.x == 1);
