// An observer in which the argument is only stringized (no code landing):
// nothing resolves, so nothing can be proved about the edit there; it compiles
// both ways and the value changes.
#include <cstring>
#define NAME_OF(x) #x
#ifdef EDITED
const char *n = NAME_OF(::L::T);
#else
const char *n = NAME_OF(T);
#endif
int main() { return std::strcmp(n, "T") == 0 ? 0 : 1; }
