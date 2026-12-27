#pragma once
struct X { explicit constexpr X() {} };
struct Y {  };
namespace acme { constexpr int k(X, int) { return 9; } }
