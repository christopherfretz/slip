#pragma once
#include "dep/d.h"
namespace acme { struct E {}; struct L { L(E) {} }; inline int operator+(L, long) { return 7; } int footprint(); }
