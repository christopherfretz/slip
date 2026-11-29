
namespace X {
enum E { e1 = 1 };
}
namespace D {
int operator+(X::E, X::E) { return 42; }
}
namespace U {
using namespace D;
struct Y {
    int operator+(int) const { return 0; }
    int f() const {
        return X::e1 + X::e1;
    }
};
}
