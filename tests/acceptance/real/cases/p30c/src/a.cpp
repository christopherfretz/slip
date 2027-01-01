// p30c: p30 without the outer unnamed namespace (the list is included directly in legacy::proj).
namespace legacy {
namespace proj {
namespace reg {
int registered = 0;
int add(int code) { registered += code; return code; }
}  // namespace reg
#define ENTRY(NAME, CODE)                 \
    namespace {                           \
    using namespace reg;                  \
    int NAME##_entry = add(CODE);  \
    }
#include "list.h"
#undef ENTRY
}  // namespace proj
}  // namespace legacy

int main() { return legacy::proj::reg::registered == 3 ? 0 : 1; }
