
namespace n {
struct Eq {
    int v;
    bool operator==(Eq rhs) const { return v == rhs.v; }
};
struct Ord {
    int v;
    int operator<=>(Ord rhs) const { return v - rhs.v; }
};
}
bool f(n::Eq a, n::Eq b, n::Ord c, n::Ord d) {
    return (a != b) && (c < d);
}
