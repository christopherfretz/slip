#pragma once
#include <string>
struct Unit { double scale; };
namespace vendor { struct Options { int level = 1; }; using Text = std::string; }
namespace acme {
struct Unit { char text[3]; };
namespace util { inline int clamp(int v) { return v < 0 ? 0 : v; } struct Options { long a, b, c; }; }
template <class T> struct Box { T value; T spare; };
}  // namespace acme
template <class T> struct Box { T value; };
