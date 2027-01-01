#pragma once
#define SET_OPS() namespace { struct Bit {}; int operator+(Bit, int) { return 7; } }
