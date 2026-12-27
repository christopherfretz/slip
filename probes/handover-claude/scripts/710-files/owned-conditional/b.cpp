#include "ns.h"
#define STR2(x) #x
#define STR(x) STR2(x)
#if __has_include(STR(x/SIZE_FN.h))
#define DEP_K 1
#endif
#include "dep.h"
int m();
int main() { return depf() + m() - 1; }
