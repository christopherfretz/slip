09 §6.2 R6c: an implicit conversion chooses a member conversion function or
converting constructor, so R6c keeps it without refusal when the types move.
Pre-image: owned `legacy::From` with `operator int() const` and `legacy::To` with
converting constructor `To(From)`; global `take(legacy::From{7})`.
Post-image: `From` and `To` move to `acme`, implicit conversions stay unchanged.
Wrong edit: refusing an implicit conversion as `implicit_split`.
