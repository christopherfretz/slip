#pragma once
#include "dep/op.h"
namespace legacy {
template <class T> int use(T t) { return t % t; }
}
