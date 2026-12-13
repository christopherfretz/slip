#pragma once
namespace other { struct seconds { explicit seconds(long) {} }; }
namespace legacy {
namespace sys {
struct Point { explicit Point(long) {} };
inline long keep(long T) {
  using namespace other;
  Point p(T);
  (void)seconds(T);
  return T;
}
}
}
