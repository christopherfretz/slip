
int f() {
    auto lam = [cap = 1](int lp) {
        int lvar = 2;
        return cap + lp + lvar;
    };
    return lam(3);
}
