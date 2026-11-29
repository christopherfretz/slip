09 §6.2 R6a (iii) (review 1 `s02`): a hidden friend that fails only (iii)
(a greedy template of the same name in `acme`) is kept unqualified and proved by
digest equality because the non-template hidden friend beats the generic template.
Pre-image: read-only `acme::to_string(const T&) == 2`; owned `legacy::Mine` with
hidden friend `to_string(const Mine&) == 1`; global `to_string(legacy::Mine{})`.
Post-image: `Mine` moves to `acme`, `to_string(acme::Mine{})` stays unqualified
and still returns 1. Wrong edit: refusing or attempting to qualify the hidden friend.
