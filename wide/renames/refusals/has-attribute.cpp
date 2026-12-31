#if defined(__has_attribute)
#if __has_attribute(format)
#define PRINTF_LIKE 1
#endif
#endif
#include <memory>
#include <string>
namespace clang {
namespace format {
struct Style { std::string name; };
inline std::unique_ptr<Style> make() { return std::make_unique<Style>(); }
}
}
namespace llvm {}
int main() { return clang::format::make()->name.size(); }
