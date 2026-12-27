#include "h.h"
namespace llvm {
class F { friend class G; int x = 7; public: int g() const { return x; } };
class G { int q; };
}
int main() { llvm::A a{3}; llvm::B b{4}; llvm::F f; return a.a + b.b == f.g() ? 7 : 50; }
