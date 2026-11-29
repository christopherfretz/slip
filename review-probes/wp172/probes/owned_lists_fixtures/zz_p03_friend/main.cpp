namespace ns {
struct S {
    friend void ff(S);
    friend void fg(int);
    friend void fd(S) {}
};
void fg(int);
}
