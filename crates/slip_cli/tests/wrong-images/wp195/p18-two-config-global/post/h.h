#pragma once
namespace acme { constexpr int val() { return 1; } }
#ifdef CFG_A
constexpr int val() { return 2; }
#else
using namespace legacy;
#endif
constexpr int get() { return acme::val(); }
