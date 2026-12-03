#pragma once
namespace acme { namespace inner { struct X { template <class T> static constexpr int peek(T t) { return requires { t.p; } ? 1 : 3; } }; } }
