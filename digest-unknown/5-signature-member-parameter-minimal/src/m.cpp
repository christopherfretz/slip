namespace legacy { struct X { int g(decltype([] { return 7; }) f) { return f(); } }; }
int main() { return legacy::X().g({}); }
