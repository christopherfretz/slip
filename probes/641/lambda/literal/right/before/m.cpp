#include "raw.h"
#define CHECK_OK(x) do { if (int e = x) return e; else { llvm::raw_svector_ostream Message; Message << #x ": did not return errc::success.\n"; r = Message.n; } } while (0)
namespace llvm { inline int closeFile(int) { return 0; }  }
int t() { int F = 0; auto L = [&] { int r = 0; CHECK_OK(llvm::closeFile(F)); return r; }; return L(); }
int main() { return t(); }
