namespace acme {
  int g() { return 1; }
  namespace sub {
    int h() { return 6; }
    int y() { return 2; }
    namespace deep { int d() { return 7; } }
  }
}
namespace modern { int k() { return 5; } }
