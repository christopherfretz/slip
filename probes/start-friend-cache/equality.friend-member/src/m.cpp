#include "d.h"
namespace legacy { struct E : B { int v; }; }
template <class T> struct Q { int v; bool operator<=>(const Q&) const requires (requires { hit(T{}); }) = default; };
bool x = Q<legacy::E>{} == Q<legacy::E>{};
extern int late; int look() { return late; }
int early = look();
int late = flag(Tag{});
int z = sizeof(K<int>);
int main() { return early == 0 ? 7 : 50; }
