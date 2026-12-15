namespace legacy { namespace yaml {
template<class T> struct Trait;
int extra() { return 3; }
} }
struct X {};
#define REGISTER(T) namespace legacy { namespace yaml { template<> struct Trait<T> { static constexpr int n = 1; }; } }
REGISTER(X)
int main() { return legacy::yaml::Trait<X>::n - 1; }
