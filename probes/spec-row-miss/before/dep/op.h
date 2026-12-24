#pragma once
namespace other {
struct W { int w; };
inline int operator%(W a, W b) { return a.w + b.w; }
}
namespace legacy {
struct S { int s; };
inline int operator%(S, S) { return 50; }
}
