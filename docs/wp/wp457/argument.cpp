#include "llvm/Support/Endian.h"
#include "llvm/Support/CBindingWrapping.h"
#include <cassert>
namespace llvm {
class MemoryBuffer;
DEFINE_SIMPLE_CONVERSION_FUNCTIONS(MemoryBuffer, LLVMMemoryBufferRef)
}
namespace llvm {
bool finish(unsigned char *Result, unsigned a) {
  return LLVM_LIKELY(support::endian::read32le(&Result[0]) == a);
}
}
