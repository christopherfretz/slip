#pragma once
namespace legacy {
struct Big { unsigned long v; };
inline bool operator==(unsigned long a, const Big &b) { return a == b.v; }
}
