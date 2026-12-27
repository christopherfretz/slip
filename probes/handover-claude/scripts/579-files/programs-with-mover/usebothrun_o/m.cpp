#include "fwd.h"
namespace legacy { class S { public: int a = 6; }; class S *p; S *q; }
int main() { legacy::S s; legacy::p = &s; legacy::q = legacy::p; return legacy::q->a; }

namespace legacy { int other() { return 1; } }
int zuse() { return legacy::other(); }
