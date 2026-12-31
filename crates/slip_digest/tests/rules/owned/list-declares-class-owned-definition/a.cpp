namespace legacy {
#define ITEM(C) class C;
#include "list.inc"
#undef ITEM
}
namespace legacy { class Gen { public: int v; }; }
int use(legacy::Gen &g) { return g.v; }
