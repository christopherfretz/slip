// p30e: p30d with a static_assert in the header's unnamed namespace instead of the using-directive; the header is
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
