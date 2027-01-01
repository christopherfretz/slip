// p30d: p30c without the macro: the header itself spells the unnamed namespace and its using-directive, and is
// included inside legacy::proj.
namespace legacy {
namespace proj {
namespace reg {
int registered = 0;
int add(int code) { registered += code; return code; }
}  // namespace reg
#include "part.h"
}  // namespace proj
}  // namespace legacy

int main() { return legacy::proj::reg::registered == 1 ? 0 : 1; }
