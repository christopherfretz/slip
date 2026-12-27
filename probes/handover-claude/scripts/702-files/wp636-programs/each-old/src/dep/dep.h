#pragma once
namespace legacy { constexpr int only() { return 1; } struct Only { int v = 1; int get() const { return v; } }; }
#define K() only()
#define TYPE() Only
#define C0() f0()
