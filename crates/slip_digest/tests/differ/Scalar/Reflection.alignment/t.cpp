// std: c++26
#include "side.h"
// §8 Scalar `Reflection.alignment`: `remove_cv` gives `int` for both aliases
// and keeps the alignment of the alias, 16 or 32.
#include "meta.h"
namespace std { namespace meta { consteval info remove_cv(info); } }
#ifdef B
typedef int T __attribute__((aligned(32)));
#else
typedef int T __attribute__((aligned(16)));
#endif
constexpr auto x = std::meta::remove_cv(^^const T);
