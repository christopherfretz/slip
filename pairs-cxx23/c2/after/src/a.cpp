#include "lib.h"
namespace acme { struct W { int x; }; int use(W w) { acme::vend::Rep<W, int>* r = nullptr; if (r) r->release(); return w.x; } }
int main() { return acme::use(acme::W{1}); }
