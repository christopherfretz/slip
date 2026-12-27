#include <memory>
struct D;
struct J { J(std::unique_ptr<D> &&q = std::unique_ptr<D>{}); };
struct D {};
int main() {}
