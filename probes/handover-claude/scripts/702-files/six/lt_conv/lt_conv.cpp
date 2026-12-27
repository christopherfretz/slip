#include <set>
namespace llvm::sys::lt_conv {
struct Arg { int v = 0; int k = 0; operator int() const { return k; } void print() const; };
inline bool operator<(const Arg &a, const Arg &b) { return a.v < b.v; }
void show(const Arg &a) { if (false) a.print(); }
bool right() { Arg a, b; a.v = 1; b.v = 2; return std::set<Arg>{a, b}.size() == 2; }
}
int main() { return llvm::sys::lt_conv::right() ? 7 : 50; }
