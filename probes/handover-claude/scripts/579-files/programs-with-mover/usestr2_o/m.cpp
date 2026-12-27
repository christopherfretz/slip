#include "str.h"
int f(legacy::Str *s) { return s->a; }

namespace legacy { int other() { return 1; } }
int zuse() { return legacy::other(); }
