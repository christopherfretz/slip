#pragma once
namespace other {
struct It { int *p; int &operator*() { return *p; } It &operator++() { ++p; return *this; } };
struct Any { It i; Any(It x) : i(x) {} };
struct R { int a[4] = {1, 2, 4, 8}; It begin() const { return {const_cast<int *>(a)}; } It end() const { return {const_cast<int *>(a) + 3}; } };
inline bool operator!=(It a, Any b) { return a.p + 1 != b.i.p; }
}
