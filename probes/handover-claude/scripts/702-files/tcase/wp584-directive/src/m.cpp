#define B(N1) namespace legacy { namespace q2 { inline int dr() { return 5; } } } namespace N1 { using namespace q2; inline int gr() { return dr(); } }
B(legacy)
namespace legacy { inline int w() { return 5; } }
int main() { return legacy::gr() - legacy::w(); }
