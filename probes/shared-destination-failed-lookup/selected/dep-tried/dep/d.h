#pragma once
inline int n = 7;
template <class T> struct Start { static int v; };
template <class T> int Start<T>::v = (n = sizeof(T) == 4 ? 7 : 50);
template <class T> struct Starts { char c[&Start<T>::v ? 1 : 2]; };
namespace acme { int toJSON(const Starts<int> &); }
