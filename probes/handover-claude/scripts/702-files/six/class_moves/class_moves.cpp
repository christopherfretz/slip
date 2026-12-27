#include <utility>
namespace base { struct B { int k = 0; }; inline bool operator==(const B &, const B &) { return true; } }
namespace llvm::sys::class_moves {
struct Arg : base::B { int v = 0; };
inline bool operator==(const Arg &a, const Arg &b) { return a.k == b.k && a.v == b.v; }
bool right() { Arg a, b; a.v = 1; b.v = 2; return !(std::make_pair(a, 1) == std::make_pair(b, 1)); }
}
int main() { return llvm::sys::class_moves::right() ? 7 : 50; }
