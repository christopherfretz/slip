#pragma once
struct Unit { double scale; };
namespace lib { struct Arg {}; int pick(Arg, long); }
namespace acme { namespace util { inline int clamp(int v) { return v; } inline int hit(int) { return 50; } } }
