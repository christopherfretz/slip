#pragma once
#define SET_OPS() namespace { template <class T> int operator+(T, int) { return 7; } }
