namespace app {
int scale(int v) { return v; }
namespace lib {
int resize(int v) { return v * 3; }
int twice(int v) { return resize(v) + resize(v); }
}  // namespace lib
}  // namespace app
int main() { return app::lib::twice(2) + app::scale(1) == 13 ? 0 : 1; }
