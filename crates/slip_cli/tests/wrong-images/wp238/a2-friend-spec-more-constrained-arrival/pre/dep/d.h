#pragma once
namespace acme { template <class U> requires true constexpr int g(U u) { if constexpr (requires { u.p; }) return 5; else return 2; } }
