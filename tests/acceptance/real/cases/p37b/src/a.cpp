// p37b: control: p37 with a plain function.
#include "vend.h"
namespace legacy::proj {
inline int rank(int v) { return swab(v); }
}  // namespace legacy::proj
int main() { return legacy::proj::rank(1) == 1 ? 0 : 1; }
