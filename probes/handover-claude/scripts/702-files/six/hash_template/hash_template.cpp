namespace gen { template <class X> int hash_value(const X &) { return 0; } template <class X> int get(const X &x) { return hash_value(x); } }
namespace llvm::sys::hash_template {
struct Arg { int v = 0; void print() const; };
inline int hash_value(const Arg &a) { return a.v; }
void show(const Arg &a) { if (false) a.print(); }
bool right() { Arg a; a.v = 1; return gen::get(a) == 1; }
}
int main() { return llvm::sys::hash_template::right() ? 7 : 50; }
