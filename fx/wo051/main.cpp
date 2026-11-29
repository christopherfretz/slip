
template <class T, class... Ts>
auto dep_only(T a, T b, T* p, Ts... ts) {
    auto r1 = a + b;
    auto r2 = a + 1;
    a += 1;
    auto r3 = -a;
    auto r4 = a[0];
    auto r5 = a(1);
    auto r6 = a->x;
    auto r7 = (ts + ...);
    auto ptr = p + 1;
    (void)r1; (void)r2; (void)r3; (void)r4; (void)r5; (void)r6; (void)r7; (void)ptr;
    return 0;
}
