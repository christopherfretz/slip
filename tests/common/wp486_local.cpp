template<class T> int run() {
    struct Local { int f(int n = sizeof(T)) { return n; } };
    return 1;
}
int use() { return run<int>(); }
