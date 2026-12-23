#include "d.h"
namespace legacy { struct E : B { int v; }; }
template <class T> concept Hits = requires (T t) { hit(t); };
int h(Hits auto) { return 0; }
int x = h(legacy::E{});
int *pa = &St<int>::v; int *pb = &St<long>::v; int zz = sizeof(K<int>);
int main() { return n; }
