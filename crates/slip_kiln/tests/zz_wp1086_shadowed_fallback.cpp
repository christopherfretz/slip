#include <cstdio>
#ifndef __has_feature
#define __has_feature(x) x::on
#endif
namespace format { inline constexpr int on = 9; }
namespace clang { namespace format { inline constexpr int on = 7; }
int get() { return static_cast<int>(__has_feature(format)); } }
namespace llvm {}
int main() { std::printf("%d %d\n", clang::format::on, clang::get()); }
