#pragma once
namespace kit { struct sink { int n = 0; }; }
namespace legacy {
template <class T> kit::sink &operator<<(kit::sink &s, const T &v) { s.n += v.v; return s; }
template <class T> int weigh(const T &v) { return v.v + 1; }
}
