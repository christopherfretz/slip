#pragma once
namespace legacy {
enum class order { big, little };
namespace en {
template <typename T> inline T read(const void *p, order) { return *(const T *)p; }
template <typename T, order O> inline T read(const void *p) { return *(const T *)p; }
inline int read16(const void *p, order o) { return read<int>(p, o); }
}
}
