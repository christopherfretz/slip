int L(long) { return 2; }
namespace legacy { namespace lib { inline int L(int) { return 1; } } }
namespace hub { using namespace legacy::lib; }
namespace user { using namespace hub; inline int u() { return L(0); } }
int main() { return user::u(); }
