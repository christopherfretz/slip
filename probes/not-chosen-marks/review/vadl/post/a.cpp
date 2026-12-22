#include "dep/dep.h"
namespace mason {
namespace json {
int quote(::llvm::raw_ostream &OS, char S) {
  unsigned char C = S;
  OS << C;
  return OS.last;
}
} }
namespace llvm { static char pickf(Fwd); }
namespace mason { namespace json {
int later() { return ::llvm::Pk<::llvm::Fwd>::v; }
} // namespace json
} // namespace mason
int main() { ::llvm::raw_ostream OS; mason::json::quote(OS, (char)120); return mason::json::later(); }
