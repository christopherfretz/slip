namespace lib {
int area(int side) { return side * side; }
int measure(long length) { return static_cast<int>(length); }
}  // namespace lib
int main() { return lib::area(2) + lib::measure(3L) == 7 ? 0 : 1; }
