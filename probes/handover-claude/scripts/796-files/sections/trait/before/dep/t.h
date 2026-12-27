#pragma once
#include "w.h"
namespace acme {
template <class T, class = void> struct has { static constexpr int v = 5; };
template <class T> struct has<T, decltype(void(T() % 1))> { static constexpr int v = 11; };
}
