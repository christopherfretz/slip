#include "dep/dep.h"
namespace llvm {
namespace json {
int quote(::llvm::raw_ostream &OS, char S) {
  unsigned char C = S;
  OS << C;
  return OS.last;
}
} // namespace json
} // namespace llvm
::llvm::enable_if_t<true> *live_use = nullptr;
int main() { ::llvm::raw_ostream OS; return llvm::json::quote(OS, (char)120); }
