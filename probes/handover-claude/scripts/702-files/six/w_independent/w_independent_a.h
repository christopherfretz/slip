#pragma once
namespace llvm { namespace msys { namespace w_independent { struct E { int v; }; template<class T> inline int f(const T&) { return 7; } } } namespace sys { namespace w_independent { inline int f(const msys::w_independent::E&) { return 50; } } } }
template<class T> int h(T x) { return f(x); }
