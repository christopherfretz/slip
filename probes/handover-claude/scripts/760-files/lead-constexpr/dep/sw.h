#pragma once
namespace acme { template <class T> constexpr void swap(T &a, T &b) { T t = a; a = b; b = t; } }
