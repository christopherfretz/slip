#include "lib.h"
namespace legacy { struct W { int x; }; int use(W w) { vend::Box<W> b{w}; return b.t.x; } }
int main() { return legacy::use(legacy::W{1}); }
