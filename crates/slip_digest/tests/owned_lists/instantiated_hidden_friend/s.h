namespace ns {
template <class T>
struct S {
    friend void hf(S) {}
    friend bool operator==(const S&, const S&) { return true; }
};
}
