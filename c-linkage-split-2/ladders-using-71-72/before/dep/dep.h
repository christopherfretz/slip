#pragma once
namespace legacy::in { extern "C" constexpr int hv(int); }
namespace legacy { using in::hv; }
namespace legacy { template<class T> constexpr int look(T t) { return hv(t); } }
