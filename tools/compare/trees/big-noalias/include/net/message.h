#pragma once
#include <cstdint>
#include <memory>
#include <string>

namespace legacy::net {
struct Login { std::string user; int attempts = 0; };
struct Logout { int reason = 0; };
template <class T> struct Envelope { T body; std::uint32_t sequence = 0; };
class Session {
  public:
    explicit Session(std::string peer);
    ~Session();
    int accept(const Login &m);
    int accept(const Envelope<Logout> &m);
    std::string trace() const;
  private:
    struct State;
    std::unique_ptr<State> state_;
};
}  // namespace legacy::net
