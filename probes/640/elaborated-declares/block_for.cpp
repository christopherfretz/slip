int f() {
    for (struct Q *p = nullptr; p;) return 1;
    return 0;
}
