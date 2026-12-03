#pragma once
namespace acme {
template <class U> constexpr int fsp(U u) { return u; }
}
namespace legacy {
template <class T> struct FS { friend constexpr int ::acme::fsp<>(int); private: int p = 10; };
}
namespace acme {
struct Other {};
}
