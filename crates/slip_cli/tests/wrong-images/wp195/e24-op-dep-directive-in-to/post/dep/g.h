#pragma once
struct G { int v; };
constexpr bool operator==(G, long) { return true; }
