#include "lib.h"
namespace acme { struct W { int x; }; int use(W w) { vend::Box<W> b{w}; return b.t.x; } }
int main() { return acme::use(acme::W{1}); }
