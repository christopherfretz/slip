#include <utility>
namespace llvm::sys::std_swap {
struct Arg { int v = 0; };
inline int swaps = 0;
inline void swap(Arg &a, Arg &b) { int t = a.v; a.v = b.v; b.v = t; ++swaps; }
int right() { std::pair<Arg, int> a, b; a.swap(b); return swaps == 1 ? 7 : 50; }
}
int main() { return llvm::sys::std_swap::right(); }
