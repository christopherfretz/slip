#pragma once
#include "kit.h"
namespace legacy {
struct Arg0 { int v; };
inline int score(const Arg0 &a) { return a.v; }
struct Arg1 { int v; };
inline int score(const Arg1 &a) { return a.v; }
struct Arg2 { int v; };
inline int score(const Arg2 &a) { return a.v; }
struct Arg3 { int v; };
inline int score(const Arg3 &a) { return a.v; }
struct Arg4 { int v; };
inline int score(const Arg4 &a) { return a.v; }
struct Arg5 { int v; };
inline int score(const Arg5 &a) { return a.v; }
inline int beside() { return 3; }
}
