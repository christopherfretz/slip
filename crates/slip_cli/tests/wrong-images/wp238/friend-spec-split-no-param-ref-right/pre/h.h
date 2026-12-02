#pragma once
namespace legacy {
template <class U> constexpr int fsp(U u) { return u; }
template <class T> struct FS { friend constexpr int fsp<>(int); private: int p = 10; };
struct Other {};
}
