namespace legacy { namespace yaml {
int held() { return 1; }
template<class T> struct ScalarTraits;
template<> struct ScalarTraits<int> { static int f(); };
int extra() {return 2;}
} }
using namespace legacy;
int yaml::ScalarTraits<int>::f() {return 0;}
int main() { return yaml::ScalarTraits<int>::f(); }
