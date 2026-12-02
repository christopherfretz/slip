namespace legacy {
template <class U> constexpr int h(U u) { if constexpr (requires { u.p; }) return 1; else return 3; }
struct C { template <class U> friend constexpr int h(U); private: int p = 1; };
}
int main() { return legacy::h(legacy::C{}); }
