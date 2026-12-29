#include "lib.h"
using namespace legacy; namespace acme { } using namespace ::acme;
using namespace acme;
namespace acme { namespace proj { struct Rec { int v; }; struct Held { int h; }; } }
namespace acme { namespace proj { int keep(Held h) { return h.h; } } }
using namespace proj;
int f() { Rec r{1}; return r.v; }
int main() { return f(); }
