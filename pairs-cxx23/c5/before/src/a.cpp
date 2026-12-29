#include "lib.h"
namespace legacy { struct W { int x; }; int use(W w) { vend::It<W> a; vend::It<const W> b(a); return w.x + (b.p ? 1 : 0); } }
int main() { return legacy::use(legacy::W{1}); }
