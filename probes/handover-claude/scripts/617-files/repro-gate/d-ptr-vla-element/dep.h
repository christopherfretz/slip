#pragma once
namespace mason { struct Dep { char c[2]; constexpr int k() const noexcept(false) { return 50; } }; inline int free1() { return 50; } struct Nowhere { int z; }; }
struct Dep { char c[1]; constexpr int k() const noexcept { return 7; } };
inline int free1() { return 7; }
