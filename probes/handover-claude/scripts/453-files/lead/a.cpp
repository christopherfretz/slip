namespace old { template <class T> requires (sizeof(T) > 1) int v(T) { return 5; } }
int g(); int main() { return old::v(1) + g(); }
