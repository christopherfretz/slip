#include "net/registry.h"

namespace legacy::net {
struct Session::State {
    std::string peer;
    Router<Known> router;
    Slot<Login> login;
};
Session::Session(std::string peer) : state_(new State{std::move(peer), {}, {}}) {}
Session::~Session() = default;
int Session::accept(const Login &m) { return state_->router.route<^^Login>() + m.attempts; }
int Session::accept(const Envelope<Logout> &m) {
    return state_->router.template route<^^legacy::net::Logout>() + Slot<Envelope<Logout>>::id + static_cast<int>(m.sequence) +
           state_->login.distance<^^Logout>();
}
std::string Session::trace() const {
    std::string out = state_->peer;
    for (int id : state_->router.seen) out += "/" + std::to_string(id);
    return out + (Slot<Login>::same<^^Login> && !Slot<Login>::same<^^Logout> ? "=" : "!") + std::to_string(Known::total);
}
static_assert(Known::knows<Login> && !Known::knows<Session>);
}  // namespace legacy::net
