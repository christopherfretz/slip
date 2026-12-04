namespace acme { struct S { int x; }; }
namespace acme { struct [[clang::availability(android, unavailable)]] T; }
int u() { acme::S s{1}; return s.x; }
