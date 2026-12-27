#pragma once
#define CHECK(e) ((e) ? "" : #e)
namespace oth {
template <class T> void swap(T &a, T &b) { T t(a); a = b; b = t; }
template <class T> void iter_swap(T *a, T *b) { swap(*a, *b); }
template <class T> bool equal(T *a, T *b) { return *a == *b; }
}
namespace legacy {
struct Arg { int v = 0; void print() const; };
inline int swaps = 0;
inline void swap(Arg &a, Arg &b) { int t = a.v; a.v = b.v; b.v = t; ++swaps; }
inline bool operator==(const Arg &a, const Arg &b) { return a.v == b.v; }
inline int helper() { return 1; }
inline const char *text() { return CHECK(legacy::helper() == 1); }
}
