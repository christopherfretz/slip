#include <memory>
#include <string>
#include <type_traits>
#include <utility>
namespace lib {
class message {
 public:
  message() : n_(new int(0)) {}
  template <typename T> message &operator<<(const T &v) { *n_ += static_cast<int>(v.size()); return *this; }
  int get() const { return *n_; }
 private:
  std::unique_ptr<int> n_;
};
}
namespace outer {
class raw_ostream {};
template <typename OStream, typename T>
std::enable_if_t<!std::is_reference_v<OStream> && std::is_base_of_v<raw_ostream, OStream>, OStream &&>
operator<<(OStream &&OS, const T &) { return std::move(OS); }
namespace legacy {
int use(const std::string &s) { return (lib::message() << s).get(); }
}
}
int main() { return outer::legacy::use("seven!!"); }
