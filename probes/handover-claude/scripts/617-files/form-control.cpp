namespace std { namespace meta { using info = decltype(^^int); } }
namespace llvm { struct X { int v; }; inline int f() { return 7; } }
int g() { return llvm::f(); }
int main() { return g(); }
