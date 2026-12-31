int v() { return 4; }
static union { int i = v(); };
namespace legacy { int g() { return 0; } }
int main() { return 4; }
