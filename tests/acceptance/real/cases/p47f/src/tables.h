#pragma once
namespace legacy::proj::tables {
struct BlueRow { static int make() { return 2; } };
struct GreenRow { static int make() { return 3; } };
template <class R> struct Pick { static int get() { return R::make(); } };
}
namespace legacy::proj::other { inline int one() { return 1; } }
