#include "gtest/gtest.h"
#include <string>
#include <type_traits>
#include <utility>
namespace lv {
class raw_ostream {};
template <typename OStream, typename T>
std::enable_if_t<!std::is_reference_v<OStream> && std::is_base_of_v<raw_ostream, OStream>, OStream &&>
operator<<(OStream &&OS, const T &) { return std::move(OS); }
namespace legacy {
int use(const std::string &s) { ::testing::Message() << s; return 0; }
}
}
int main() { return lv::legacy::use("x"); }
