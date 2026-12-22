namespace lib {
int minus(int a, int b) { return a - b; }
int apart(int a, int b) { return a < b ? b - a : 0; }
}  // namespace lib
int main() { return lib::apart(3, 2) == -1 ? 0 : 1; }
