namespace std { namespace meta { using info = decltype(^^int); } }
template<std::meta::info R> struct Gen { int go() { typename [:R:] x{}; return x.k(); } };
namespace llvm { struct Dep { int k() const { return 7; } }; int h() { return Gen<^^llvm::Dep>().go(); } }
int main() { return llvm::h(); }
