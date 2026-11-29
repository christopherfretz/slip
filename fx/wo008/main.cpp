
namespace n {
struct S {
    int v;
    bool operator==(int x) const { return v == x; }
    int operator<=>(int x) const { return v - x; }
};
}
bool f(n::S s) {
    return (1 == s) && (2 < s);
}
