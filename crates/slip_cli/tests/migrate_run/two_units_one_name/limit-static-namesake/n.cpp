namespace acme { static int k() { return 9; } }
namespace legacy { int k(); }
int g() { return acme::k(); }
