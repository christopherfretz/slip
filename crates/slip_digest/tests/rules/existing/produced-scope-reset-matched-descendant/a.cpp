namespace legacy { int g() { return 1; } }
namespace legacy2 { int h() { return 6; } }
namespace acme {
  int k() { return 5; }
  namespace sub {
    int y() { return 2; }
    namespace deep { int d() { return 7; } }
  }
}
