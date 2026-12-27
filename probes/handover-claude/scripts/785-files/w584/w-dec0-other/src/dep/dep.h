#pragma once
struct X { explicit constexpr X() {} };
struct Y {  };
namespace acme { constexpr int other(X, int) { return 9; } }
