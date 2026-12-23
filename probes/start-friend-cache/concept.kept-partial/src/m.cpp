#include "d.h"
namespace legacy { struct E : B { int v; }; }
template <class T> concept Hits = requires (T t) { hit(t); };
int h(Hits auto) { return 0; }
int x = h(legacy::E{});
struct Later { };
int zz = sizeof(K<int>);
int main() { return full<Later>::value; }
