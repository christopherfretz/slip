#include "dep/dep.h"
namespace llvm {
namespace json {
int quote(::llvm::raw_ostream &OS, char S) {
  unsigned char C = S;
  OS << C;
  return OS.last;
}
} }
namespace llvm { struct Fwd { int i; }; }
namespace llvm { namespace json {
int later() { return sizeof(::llvm::pick<::llvm::Fwd>()) - 1; }
} // namespace json
} // namespace llvm
int main() { ::llvm::raw_ostream OS; llvm::json::quote(OS, (char)120); return llvm::json::later(); }
