namespace legacy { inline int k() { return 7; } }
namespace n = legacy;
int main() { return n::k(); }
