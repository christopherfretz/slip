namespace std { namespace meta { using info = decltype(^^int); } }
namespace llvm { struct X { int v; }; inline int f() { return 7; } }
constexpr auto r = ^^llvm::X;
constexpr auto n = ^^llvm;
int g() { typename [:r:] x{7}; return x.v; }
int main() { return g(); }
