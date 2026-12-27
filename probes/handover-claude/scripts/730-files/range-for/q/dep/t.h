#pragma once
#include "o.h"
namespace legacy { template <class T> struct Sum { static int of(T t) { int s = 0; for (int x : t) s += x; return s; } }; }
