#pragma once
inline int hv(...) { return 9; }
template<class T> int look(T t) { return hv(t); }
namespace legacy { struct N { int n; }; int hv(N); }