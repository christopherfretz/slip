#include "dep/value.h"
namespace llvm {
namespace json {
int moving_anchor() { return 1; }
static void quote(raw_ostream &OS, const char *S) {
  for (; *S; ++S) {
    unsigned char C = *S;
    OS << C;
  }
}
void print(raw_ostream &OS) { quote(OS, "x"); }
} // namespace json
} // namespace llvm
