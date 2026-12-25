namespace lib {
int scale(int v) { return v * 3; }
}  // namespace lib
using lib::scale;
int main() { return scale(2) == 6 ? 0 : 1; }
