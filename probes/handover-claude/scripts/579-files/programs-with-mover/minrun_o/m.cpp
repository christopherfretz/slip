#include "str.h"
int main() { legacy::Str s; return legacy::keep(&s); }

namespace legacy { int other() { return 1; } }
int zuse() { return legacy::other(); }
