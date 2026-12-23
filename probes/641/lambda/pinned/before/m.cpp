#include "raw.h"
#define CHECK_OK(x) do { if (int e = x) return e; else { raw_svector_ostream Message; Message << #x ": did not return errc::success.\n"; r = Message.n; } } while (0)
using namespace llvm;
static int t() { int F = 0, *File = &F; auto L = [&] { int r = 0; CHECK_OK(sys::fs::closeFile(*File)); return r; }; return L(); }
int main() { return t(); }
