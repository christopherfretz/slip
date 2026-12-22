#include "box.h"
int main() {
  lib::box b(2, 3);
  const lib::box& r = b;
  const lib::box* p = &b;
  return b.surface() + r.surface() + p->surface() + b.volume(2) == 30 ? 0 : 1;
}
