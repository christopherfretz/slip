int L(long) { return 2; }
namespace legacy { namespace lib { inline int L(int) { return 1; } inline int K() { return 0; } } }
namespace w { using namespace legacy::lib; }
int main() { using namespace w; return L(0) * 10 + K(); }
