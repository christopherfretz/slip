#pragma once
namespace legacy {
struct Ref { const char *p; };
inline int &operator+=(int &a, Ref) { return a; }
}
