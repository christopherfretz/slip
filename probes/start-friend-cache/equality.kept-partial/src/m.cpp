#include "d.h"
namespace legacy { struct E : B { int v; }; }
template <class T> struct Q { int v; bool operator<=>(const Q&) const requires (requires { hit(T{}); }) = default; };
bool x = Q<legacy::E>{} == Q<legacy::E>{};
struct Later { };
int zz = sizeof(K<int>);
int main() { return full<Later>::value; }
