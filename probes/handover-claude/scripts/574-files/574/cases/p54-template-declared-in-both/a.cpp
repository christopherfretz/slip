#include "dep/dep.h"
namespace legacy { int f() { return 0; } template <class T> int e(T); extern template int e(int); }
int main() { return legacy::e(0); }
