#include <cstdio>
// A class with a conversion to a pointer; a namespace-scope operator taking the class.
namespace legacy { struct W { operator int*() const { static int x; return &x; } }; }
namespace legacy { inline int* operator+(W, long) { puts("  legacy::operator+(W,long)"); return nullptr; } }
template <class T> int* h(T* p, legacy::W w) { return w + 1; }
template <class T> int* h2(T* p, legacy::W w) { return p, w + 1; }
int main() { int i; puts("w + 1 with W operand:"); h(&i, legacy::W{}); }
