09 §7 U1 (i), §6.2 R4: a paired directive is written only if the movers'
view (`acme`) is declared before `q` post-image; otherwise U1 leaves the directive
unpaired and qualifies each reached mover by R4.
Pre-image: read-only `legacy::dep` precedes `using namespace legacy;`, while owned
`legacy::mine` is declared after `using namespace legacy;`.
Post-image: `using namespace legacy;` is not paired (`acme` is undeclared at line
3), and `mine` is qualified as `acme::mine`. Wrong edit: inserting `using
namespace acme;` at line 4 fails to compile (`expected namespace name`).
