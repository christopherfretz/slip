namespace legacy {
constexpr int keep() { return 1; }
namespace sys {
namespace {
constexpr int hidden() { return 2; }
}
static constexpr int file_local() { return 3; }
inline namespace v2 {
constexpr int fresh() { return hidden() + file_local(); }
}
constexpr int api() { return fresh() + keep(); }
}
}
static_assert(legacy::keep() == 1);
static_assert(legacy::sys::fresh() == 5);
static_assert(legacy::sys::api() == 6);
int main() { return 0; }
