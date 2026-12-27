#pragma once
template <class T> constexpr bool ok = sizeof(T) == 4;
namespace acme { template <class T> constexpr bool ok = sizeof(T) == 8; }
