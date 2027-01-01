#include "link.h"
#include "eval.h"
bool both(legacy::link::Link &l, legacy::eval::Eval &e) { return l.emitAdd({1}) || e.emitAdd({2}); }
