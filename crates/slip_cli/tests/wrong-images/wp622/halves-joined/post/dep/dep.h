#pragma once
namespace acme { extern "C" constexpr int hv(int); }
namespace acme { template <class T> constexpr int look(T t) { return hv(t); } }
