`spec/migrate.md` §4.3: an `only` unit can still end as a stayer. The allow-list names
the explicit specialisation `legacy::Traits<int>` and `legacy::moved`; the primary
`legacy::Traits` is outside it and stays (S3, `outside_only`), so S7 keeps the
specialisation with it (the survey case `survey-only-stayers-reported` shows the line
the report gives it). `moved` moves.
Post-image: `moved` is written in `acme` and names `legacy::Traits<int>`.
Wrong edit: moving the specialisation away from its primary is ill-formed.
