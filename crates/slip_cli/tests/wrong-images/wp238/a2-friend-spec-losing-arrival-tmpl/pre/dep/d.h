#pragma once
namespace acme { template <class U> requires false constexpr int g(U u) { return 9; } }
