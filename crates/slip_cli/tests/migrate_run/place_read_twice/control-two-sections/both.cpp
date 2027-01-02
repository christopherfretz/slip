#include "link.h"
#include "eval.h"
bool both(legacy::interp::Link &l, legacy::interp::Eval &e) { return l.emitAdd({1}) || e.emitAdd({2}); }
