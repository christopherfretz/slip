#pragma once
namespace legacy::vend {
namespace { constexpr int WIDTH = 64; }
template <class T> struct Slot { alignas(WIDTH) T value; };
}
