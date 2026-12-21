#include <string>
namespace llvm {
struct S { const char *p; S(const char *q) : p(q) {} };
} // namespace llvm
