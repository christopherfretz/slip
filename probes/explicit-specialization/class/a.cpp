namespace legacy { template <class T> struct V { static int k() { return 1; } }; }
template <> struct legacy::V<int> { static int k() { return 2; } };
int main() { return legacy::V<int>::k(); }
