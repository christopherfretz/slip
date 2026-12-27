#include "dep/d.h"
extern "C" int printf(const char *, ...);
#define CHECK(c) (c)
template <class T> int use(const T &) { return 1; }
namespace llvm { struct W {}; template <class T> W pick(T x) { return {}; } }
template <class T> int call(T x) { auto w = CHECK(llvm::pick(x)); return use(w); }
int main() { printf("none\n"); }
