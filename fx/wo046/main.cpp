
namespace X {
enum E { e1 = 1 };
}
namespace D {
int operator+(X::E, X::E) { return 42; }
}
struct Y {
    int operator+(int) const { return 0; }
    int f() const {
        using namespace D;
        return X::e1 + X::e1;
    }
};
