namespace target { namespace NN { struct Z; } }
namespace old { namespace NN { inline int k() { return 7; } } }
int main() { using namespace old::NN; return k(); }
