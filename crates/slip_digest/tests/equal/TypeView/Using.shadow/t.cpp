#include "side.h"
// §4.3 TypeView `Using.shadow`: two using-shadows for one class.
namespace a { struct S {}; } namespace b { using a::S; } using a::S;
#ifdef B
b::S v;
#else
S v;
#endif
