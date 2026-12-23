#include "gtest/gtest-printers.h"
#include <sstream>
#include "llvm/Support/raw_ostream.h"
#include "hex.h"
namespace mason { namespace yaml { struct Output { int n; }; template <class T, class = void> struct has_DocumentListTraits : std::false_type { };
template <typename T> inline std::enable_if_t<has_DocumentListTraits<T>::value, Output &> operator<<(Output &yout, T &docList) { return yout; } } }
namespace mason { namespace yaml { inline mason::raw_ostream &operator<<(mason::raw_ostream &OS, const llvm::yaml::Hex8 &) { return OS; } } }
static int bytes;
namespace testing { namespace internal { void PrintBytesInObjectTo(const unsigned char *, size_t, std::ostream *) { bytes = 7; } } }
int main() { std::ostringstream o; llvm::yaml::Hex8 x(65); testing::internal::PrintWithFallback(x, &o); return bytes ? bytes : o.str().size() ? 50 : 40; }
