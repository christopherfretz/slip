#pragma once
#include "own.h"
namespace acme::util {
template <class T> struct Tag { int bytes() const { return sizeof(T); } };
inline int weigh(Tag<Unit> t) { return t.bytes(); }
}
