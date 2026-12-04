namespace legacy { namespace det { namespace a { inline int ka() { return 1; } } } }
namespace legacy { namespace q { using namespace ::legacy::det; } inline int mv() { return 0; } }
int u() { return legacy::q::a::ka(); }
int main() { return u() + legacy::mv(); }
