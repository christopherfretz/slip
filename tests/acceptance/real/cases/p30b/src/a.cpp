// p30b: p30 without the using-directive (the nested unnamed namespaces name reg:: explicitly).
namespace legacy {
namespace proj {
namespace reg {
int registered = 0;
int add(int code) { registered += code; return code; }
}  // namespace reg
namespace {
#define ENTRY(NAME, CODE)                     \
    namespace {                               \
    int NAME##_entry = reg::add(CODE); \
    }
#include "list.h"
#undef ENTRY
}  // namespace
}  // namespace proj
}  // namespace legacy

int main() { return legacy::proj::reg::registered == 3 ? 0 : 1; }
