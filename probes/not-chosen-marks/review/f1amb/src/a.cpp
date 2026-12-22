#include "dep/dep.h"
namespace llvm {
namespace json {
int quote(::llvm::raw_ostream &OS, char S) {
  unsigned char C = S;
  OS << C;
  return OS.last + 10 * ::llvm::seen<::llvm::Writer<7>>(0);
}
} // namespace json
} // namespace llvm
int main() { ::llvm::raw_ostream OS; return llvm::json::quote(OS, (char)120); }
