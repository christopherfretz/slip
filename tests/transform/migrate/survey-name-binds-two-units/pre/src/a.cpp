namespace legacy {
inline int f(int x) { return x; }
inline int f(double x) { return static_cast<int>(x); }
inline int mover() { return 1; }
}
int main() {
    return legacy::f(1) + legacy::f(2.0) + legacy::mover();
}
