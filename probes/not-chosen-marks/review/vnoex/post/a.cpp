#include "dep/dep.h"
namespace mason {
namespace json {
int quote(::llvm::raw_ostream &OS, char S) {
  unsigned char C = S;
  OS << C;
  return OS.last;
}
} }
namespace llvm { struct Fwd { int i; }; }
namespace mason { namespace json {
int later() { return noexcept(::llvm::g<::llvm::Fwd>()); }
} // namespace json
} // namespace mason
int main() { ::llvm::raw_ostream OS; mason::json::quote(OS, (char)120); return mason::json::later(); }
