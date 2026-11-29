namespace llvm {
namespace acme {
inline int f() { return 1; }
}
}
namespace llvm::acme {
inline int g() { return 2; }
}
namespace llvm::acme::d {
inline int h() { return 3; }
}
