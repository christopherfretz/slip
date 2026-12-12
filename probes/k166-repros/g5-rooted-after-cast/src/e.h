#pragma once
namespace legacy {
enum class endianness { big, little };
namespace support { namespace endian {
template <typename V, endianness E> V read(const void *p) { return *(const V *)p; }
inline int other() { return 0; }
}}}
