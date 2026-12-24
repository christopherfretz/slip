#pragma once
namespace acme { extern "C" int h(int); }
inline bool same(int (*f)(int)) { return f == &acme::h; }
