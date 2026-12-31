namespace { static union { int i; }; }
namespace legacy { int g() { return 0; } }
int main() { i = 4; return i; }
