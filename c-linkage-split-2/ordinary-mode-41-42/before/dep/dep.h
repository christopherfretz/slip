#pragma once
namespace legacy { extern "C" constexpr int hv(int); }
namespace legacy { template<class T> constexpr int look(T t) { return hv(t); } }
#define HV() hv
