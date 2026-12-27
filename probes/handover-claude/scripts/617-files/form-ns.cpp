namespace llvm { struct X { int v; }; inline int f() { return 7; } }
constexpr auto n = ^^llvm; static_assert(n == ^^llvm); int g() { return llvm::f(); }
int main() { return g(); }
