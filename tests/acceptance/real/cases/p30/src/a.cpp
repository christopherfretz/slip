// p30: an owned unit opens legacy::proj and an unnamed namespace in it, then includes an X-macro list whose
// entries expand to further unnamed namespaces with a using-directive. Each nested unnamed namespace is written in
// the macro of a.cpp, and expanded at a call in list.h, inside an opening of a.cpp.
namespace legacy {
namespace proj {
namespace reg {
int registered = 0;
int add(int code) { registered += code; return code; }
}  // namespace reg
namespace {
#define ENTRY(NAME, CODE)                 \
    namespace {                           \
    using namespace reg;                  \
    int NAME##_entry = add(CODE);  \
    }
#include "list.h"
#undef ENTRY
}  // namespace
}  // namespace proj
}  // namespace legacy

int main() { return legacy::proj::reg::registered == 3 ? 0 : 1; }
