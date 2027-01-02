#include "link.h"
#include "eval.h"
#include <cstdio>
bool both(legacy::interp::Link &l, legacy::interp::Eval &e) { return l.emitAdd0({1}) || e.emitAdd0({2}); }
int main() {
  legacy::interp::Link l;
  legacy::interp::Eval e;
  std::printf("%d %d %d\n", both(l, e), l.emitAdd39({1}), e.emitAdd39({2}));
}
