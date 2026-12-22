namespace app {
int scale(int v) { return v; }
namespace lib {
int scale(int v) { return v * 3; }
int twice(int v) { return scale(v) + scale(v); }
}  // namespace lib
}  // namespace app
int main() { return app::lib::twice(2) + app::scale(1) == 13 ? 0 : 1; }
