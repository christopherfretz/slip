#include "dep/dep.h"
namespace llvm {
namespace json {
int quote(::llvm::raw_ostream &OS, char S) {
  unsigned char C = S;
  OS << C;
  return OS.last;
}
} }
namespace llvm { static char pickf(Fwd); }
namespace llvm { namespace json {
int later() { return ::llvm::Pk<::llvm::Fwd>::v; }
} // namespace json
} // namespace llvm
int main() { ::llvm::raw_ostream OS; llvm::json::quote(OS, (char)120); return llvm::json::later(); }
