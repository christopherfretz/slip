namespace lib {
int minus(int a, int b) { return a - b; }
int apart(int a, int b) { return a < b ? b - a : 0; }
}  // namespace lib
int main() { return lib::minus(2, 3) == -1 ? 0 : 1; }
