#include "lib.h"
namespace acme { struct W { int x; }; int use(W w) { vend::Opt<W> o; o.destroy_impl(); return w.x; } }
int main() { return acme::use(acme::W{1}); }
