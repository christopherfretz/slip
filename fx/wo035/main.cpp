
namespace ops {
struct N {
    int v;
    N operator+(N r) const { return {v + r.v}; }
    N operator-() const { return {-v}; }
    int operator[](int i) const { return v + i; }
    int operator()(int i) const { return v * i; }
    bool operator==(int x) const { return v == x; }
    int operator<=>(int x) const { return v - x; }
};
N operator*(N a, N b) { return {a.v * b.v}; }
N operator,(N a, N b) { return {a.v + b.v}; }
struct Target { int z; };
struct Ptr {
    Target* p;
    Target* operator->() const { return p; }
};
struct Iter {
    int* p;
    bool operator!=(Iter o) const { return p != o.p; }
    Iter& operator++() { ++p; return *this; }
    int operator*() const { return *p; }
};
struct Range {
    int data[2];
    Iter begin() { return {data}; }
    Iter end() { return {data + 2}; }
};
enum E { E1 = 1, E2 = 2 };
}

int test_all(ops::N a, ops::N b, ops::Ptr p, ops::Range r, ops::E e) {
    ops::N s = a + b;
    ops::N m = a * b;
    ops::N u = -a;
    int sub = a[1];
    int call = a(2);
    int arr = p->z;
    bool rw1 = a != 3;
    bool rw2 = 3 == a;
    bool rw3 = 4 < a;
    ops::N cm = (a, b);
    int bi = e + ops::E2;
    int sum = 0;
    for (int x : r) {
        sum += x;
    }
    return s.v + m.v + u.v + sub + call + arr + rw1 + rw2 + rw3 + cm.v + bi + sum;
}
