#include "raw.h"
#define CHECK_OK(x) do { if (int e = x) return e; else { mason::raw_svector_ostream Message; Message << #x ": did not return errc::success.\n"; r = Message.n; } } while (0)
namespace mason { inline int closeFile(int) { return 0; } template <std::size_t N, class = std::enable_if_t<N == sizeof("llvm::closeFile(F): did not return errc::success.\n")>> raw_ostream &operator<<(raw_svector_ostream &OS, const char (&)[N]) { OS.n = 50; return OS; } }
int t() { int F = 0; auto L = [&] { int r = 0; CHECK_OK(mason::closeFile(F)); return r; }; return L(); }
int main() { return t(); }
