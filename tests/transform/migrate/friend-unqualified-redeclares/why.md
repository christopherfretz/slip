09 §7 U4: an unqualified friend declaration that redeclares an earlier
declaration on the other side is respelled with a qualifier (`friend struct
legacy::DepFriend;`), which is well-formed because the entity was declared earlier.
Pre-image: read-only `legacy::DepFriend` (stays, S1); moving `legacy::Box` writes
`friend struct DepFriend;` so `DepFriend::get` reads private `secret == 9`.
Post-image: `friend struct legacy::DepFriend;`. Wrong edit: keeping unqualified
`friend struct DepFriend;` in `acme::Box` befriends `acme::DepFriend` and fails
access check on `Box::secret`.
