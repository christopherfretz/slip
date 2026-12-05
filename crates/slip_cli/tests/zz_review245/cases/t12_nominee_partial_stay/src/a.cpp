int L(long) { return 2; }
namespace legacy { namespace lib { inline int L(int) { return 1; } inline int K() { return 0; } } }
int main() { using namespace legacy::lib; return L(0) * 10 + K(); }
