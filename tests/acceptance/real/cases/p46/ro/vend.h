#pragma once
namespace legacy { namespace vend {
namespace {
struct Less { bool operator()(int a, int b) const { return a < b; } };
}
inline bool less(int a, int b) { return Less()(a, b); }
} }
