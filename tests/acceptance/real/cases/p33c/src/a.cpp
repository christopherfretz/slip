#include <boost/variant.hpp>
namespace legacy::proj::garden::pages::entries {
struct alpha_entry_of_the_garden {};
struct beta_entry_of_the_garden {};
struct gamma_entry_of_the_garden {};
struct delta_entry_of_the_garden {};
struct epsilon_entry_of_the_garden {};
struct zeta_entry_of_the_garden {};
struct eta_entry_of_the_garden {};
struct theta_entry_of_the_garden {};
struct iota_entry_of_the_garden {};
struct kappa_entry_of_the_garden {};
struct lambda__entry_of_the_garden {};
struct mu_entry_of_the_garden {};
struct nu_entry_of_the_garden {};
struct xi_entry_of_the_garden {};
struct omicron_entry_of_the_garden {};
struct pi_entry_of_the_garden {};
struct rho_entry_of_the_garden {};
using entry_type = boost::variant<
    alpha_entry_of_the_garden,
    beta_entry_of_the_garden,
    gamma_entry_of_the_garden,
    delta_entry_of_the_garden,
    epsilon_entry_of_the_garden,
    zeta_entry_of_the_garden,
    eta_entry_of_the_garden,
    theta_entry_of_the_garden,
    iota_entry_of_the_garden,
    kappa_entry_of_the_garden,
    lambda__entry_of_the_garden,
    mu_entry_of_the_garden,
    nu_entry_of_the_garden,
    xi_entry_of_the_garden,
    omicron_entry_of_the_garden,
    pi_entry_of_the_garden,
    rho_entry_of_the_garden>;
}  // namespace legacy::proj::garden::pages::entries
int main()
{
    using namespace legacy::proj::garden::pages::entries;
    entry_type s = alpha_entry_of_the_garden{};
    return s.which() == 0 ? 0 : 1;
}
