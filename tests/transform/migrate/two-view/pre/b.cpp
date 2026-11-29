#include "mine.h"
constexpr int check_views() {
  legacy::sub::Dep d{4};
  legacy::sub::Mine m{d, 5};
  return legacy::sub::dep_val(d.v) + m.k;
}
static_assert(check_views() == 9);
