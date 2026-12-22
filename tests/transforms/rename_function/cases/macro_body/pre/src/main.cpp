namespace lib {
int scale(int v) { return v * 3; }
}  // namespace lib
#define SCALED(v) lib::scale(v)
int main() { return SCALED(2) + lib::scale(1) == 9 ? 0 : 1; }
