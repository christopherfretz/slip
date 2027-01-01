#include "held.h"
namespace legacy { namespace other {
inline int f() { return 1; }
} }
int main() { return legacy::other::f() - legacy::proj::held(); }
