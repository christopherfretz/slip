#pragma once
#define SET_T() namespace { template <class T> int operator+(T, int) { return 7; } }
#define ADD(x) (x + 1)
