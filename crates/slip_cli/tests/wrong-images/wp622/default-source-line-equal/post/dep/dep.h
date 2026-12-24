#pragma once
extern "C" int c(int = __builtin_LINE());
namespace acme { extern "C" int c(int = __builtin_LINE()); }
