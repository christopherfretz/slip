#pragma once
struct Unit { double scale; };
namespace lib { struct Arg {}; int pick(Arg, long); }
namespace acme { namespace util { inline int clamp(int v) { return v; } template<class T> inline int operator+(T, long) { return 50; } } }
