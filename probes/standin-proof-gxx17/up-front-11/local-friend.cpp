namespace llvm { template<class T> struct I { friend bool operator==(const I&, const I&){return true;} }; }
void g(){ struct Entry {}; llvm::I<Entry> a; }
namespace clang { template<class T> bool operator==(T, T); }
