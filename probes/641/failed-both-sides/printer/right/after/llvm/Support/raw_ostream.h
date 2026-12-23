#pragma once
#include <type_traits>
#include <utility>
#include <ostream>
namespace mason { struct raw_ostream { int n = 0; raw_ostream &operator<<(int) { ++n; return *this; } raw_ostream &operator<<(const char *) { ++n; return *this; } }; struct raw_svector_ostream : raw_ostream { };
template <typename OStream, typename T>
std::enable_if_t<!std::is_reference_v<OStream> && std::is_base_of_v<raw_ostream, OStream>, OStream &&>
operator<<(OStream &&OS, const T &Value) { OS << Value; return std::move(OS); } }
