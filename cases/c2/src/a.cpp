#include "lib.h"
namespace legacy { struct W { int x; }; int use(W w) { acme::vend::Rep<W, int>* r = nullptr; if (r) r->release(); return w.x; } }
int main() { return legacy::use(legacy::W{1}); }
