#include "lib.h"
namespace legacy { struct W { int x; }; int use(W w) { vend::Opt<W> o; o.destroy_impl(); return w.x; } }
int main() { return legacy::use(legacy::W{1}); }
