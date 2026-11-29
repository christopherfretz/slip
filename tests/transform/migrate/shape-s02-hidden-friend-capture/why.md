09 §6.2 R6a (iii), §19 MF5 (review 1 `s02_hidden_friend_capture`): a hidden
friend of a moving class that fails only R6a (iii) against a greedy template in
`acme` is kept unqualified and proved by digest equality.
Pre-image: read-only `acme::to_string(const T&) == 2`; owned `legacy::Mine` with
hidden friend `to_string(const Mine&) == 1`; global `to_string(legacy::Mine{}) == 1`.
Post-image: `Mine` moves to `acme`, `to_string(acme::Mine{}) == 1` kept (the
non-template hidden friend beats the greedy template).
