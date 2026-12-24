#pragma once
#include <meta>
#include "cfg/config.h"
namespace legacy::util {
template <std::meta::info T> inline constexpr std::size_t bytes = std::meta::size_of(T);
template <std::meta::info T> struct Tag { std::size_t bytes() const { return util::bytes<T>; } };
inline std::size_t weigh(Tag<^^Unit> t) { return t.bytes(); }
inline std::size_t weigh(Tag<^^Setting> t) { return t.bytes() * 2; }
inline std::size_t weigh(Tag<^^vendor::Options> t) { return t.bytes() * 3; }
inline std::size_t weigh(Tag<^^Box<Unit>> t) { return t.bytes() * 5; }
template <std::meta::info T> inline int users = 0;
inline int *unit_users() { return &users<^^Unit>; }
}  // namespace legacy::util
