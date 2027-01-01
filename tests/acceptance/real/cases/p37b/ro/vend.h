// read-only: functions of legacy itself, which stay
#pragma once
namespace legacy {
inline int swab(int v) { return v; }
template <class To, class From> To convert(From v) { return static_cast<To>(v); }
}
