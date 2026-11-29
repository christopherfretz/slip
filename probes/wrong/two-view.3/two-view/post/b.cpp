#include "mine.h"
constexpr int check_views() {
  legacy::sub::Dep d{4};
  acme::sub::Mine m{d, 5};
  return acme::sub::dep_val(d.v) + m.k;
}
static_assert(check_views() == 9);
