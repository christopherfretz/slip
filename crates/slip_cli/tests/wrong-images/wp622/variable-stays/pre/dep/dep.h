#pragma once
namespace legacy { extern "C" int v; }
inline int get() { return legacy::v; }
