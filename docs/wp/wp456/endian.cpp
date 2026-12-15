#include "llvm/Support/Endian.h"
#include <cassert>
namespace llvm {
void finish(unsigned char *Result, unsigned a) {
  support::endian::write32le(&Result[0], a);
}
}
