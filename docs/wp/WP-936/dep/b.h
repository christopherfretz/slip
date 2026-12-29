#pragma once
#include <type_traits>
namespace acme {
struct raw {};
template <typename OStream, typename T>
std::enable_if_t<!std::is_reference_v<OStream> && std::is_base_of_v<raw, OStream>, OStream &&>
operator<<(OStream &&os, const T &) { return static_cast<OStream &&>(os); }
}
