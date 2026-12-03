// A use of a body token that is no row: stringized. An edit of the body changes a value silently.
#include <cstring>
namespace acme { inline int f() { return 1; } }
#define STR(x) #x
#define XSTR(x) STR(x)
#ifdef EDITED
#define NAME ::acme::f
#else
#define NAME ::legacy::f
#endif
// one body token sequence, two uses: one reaches the parser nowhere (stringized), one would be a row
int main() { const char *n = XSTR(NAME); return std::strcmp(n, "::legacy::f") == 0 ? 0 : 1; }
