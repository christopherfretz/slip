#include "gtest/gtest-printers.h"
#include <sstream>
#include "llvm/Support/raw_ostream.h"
#include "x.h"
namespace mason { inline std::ostream &operator<<(std::ostream &S, const llvm::X &) { return S; } }
static int bytes;
namespace testing { namespace internal { void PrintBytesInObjectTo(const unsigned char *, size_t, std::ostream *) { bytes = 7; } } }
int main() { std::ostringstream o; llvm::X x{1}; testing::internal::PrintWithFallback(x, &o); return bytes ? bytes : 50; }
