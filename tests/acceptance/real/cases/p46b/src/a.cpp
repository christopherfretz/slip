#include <vend.h>
namespace legacy { namespace proj {
inline int f() { return vend::less(1, 2) ? 1 : 0; }
} }
int main() { return legacy::proj::f() - 1; }
