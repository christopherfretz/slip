#pragma once
namespace legacy {
struct A { char c; };
constexpr int pick(A, long) { return 1; }
}
