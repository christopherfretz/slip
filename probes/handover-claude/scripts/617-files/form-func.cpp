namespace std { namespace meta { using info = decltype(^^int); } }
namespace llvm { struct X { int v; }; inline int f() { return 7; } }
constexpr auto r = ^^llvm::f; int g() { return [:r:](); }
int main() { return g(); }
