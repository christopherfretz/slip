#pragma once
#include <string>
struct Unit { double scale; };
namespace vendor { struct Options { int level = 1; }; using Text = std::string; }
namespace other { namespace util { inline int clamp(int v) { return v < 0 ? 0 : v; } } }
template <class T> struct Box { T value; };
