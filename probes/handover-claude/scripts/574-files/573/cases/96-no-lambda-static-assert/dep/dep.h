#pragma once
namespace legacy {
struct B { static constexpr int k() { return 4; } int m() { return 3; } };
struct S : B {};
}
#define DEPK() B::k()
