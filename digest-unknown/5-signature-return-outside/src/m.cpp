inline decltype([] { return 7; }) g() { return {}; }
namespace legacy { int g() { return 0; } }
int main() { return g()(); }
