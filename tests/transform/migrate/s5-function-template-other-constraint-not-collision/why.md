09 §4 S5, §20 (WP-178 ruling 4): two function templates differing in a `requires`
constraint have distinct entity keys under 03 §2 and coexist in `acme`, so S5
does not report a collision and the constrained template moves.
Pre-image: read-only unconstrained `acme::pick(const T&) == 100`; owned
constrained `legacy::pick(const T&)` and `legacy::Tagged`.
Post-image: `Tagged` and constrained `pick` move into `acme` alongside
unconstrained `acme::pick`. Wrong edit: matching templates by name falsely pins `pick`.
