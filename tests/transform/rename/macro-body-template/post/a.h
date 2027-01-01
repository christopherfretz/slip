#pragma once
namespace a {
template <class T> int g() { return sizeof(T); }
}
#define REG(T) int reg_##T() { return a::g<T>(); }
#define REG2(T) int reg2_##T() { return ::a::g<T>() + 1; }
