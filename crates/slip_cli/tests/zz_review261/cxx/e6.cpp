namespace n { int a(); }
namespace n __attribute__((availability(macos, introduced=10.1, deprecated=10.2))) { int b(); }
int u() { return n::a(); }
