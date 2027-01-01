#pragma once
#define SET_T() namespace { constexpr int operator""_u(unsigned long long v) { return (int)v; } }
#define V() 5_u
