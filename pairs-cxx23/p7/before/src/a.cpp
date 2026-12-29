#include "lib.h"
using namespace legacy;
using namespace acme;
namespace legacy { namespace proj { struct Rec { int v; }; struct Held { int h; }; } }
namespace legacy { namespace proj { int keep(Held h) { return h.h; } } }
using namespace proj;
int f() { Rec r{1}; return r.v; }
int main() { return f(); }
