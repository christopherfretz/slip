#include "user.h"
const char *f(legacy::Meta m) { return m.s.data; }

namespace legacy { int other() { return 1; } }
int zuse() { return legacy::other(); }
