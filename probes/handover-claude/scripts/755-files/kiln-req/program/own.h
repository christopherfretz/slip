#pragma once
#define U() using ::legacy::D::g
namespace legacy { namespace D { constexpr int g() { return 7; } } U(); inline int f() { return g(); } }
