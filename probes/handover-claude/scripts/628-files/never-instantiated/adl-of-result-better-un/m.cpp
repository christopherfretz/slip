#include "dep/d.h"
extern "C" int printf(const char *, ...);
#define CHECK(c) (c)
template <class T> int use(const T &) { return 1; }
namespace llvm { struct W {}; template <class T> W pick(T x) { return {}; } }
template <class T> int call(T x) { return CHECK(use(llvm::pick(x))); }
int main() { printf("none\n"); }
