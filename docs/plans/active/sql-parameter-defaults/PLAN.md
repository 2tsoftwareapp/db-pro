# SQL parameter defaults (#662, part 2)

State: REVIEW

#811 shipped parsing, typed binding and Enter-to-run in the query workbench. This closes what it left:

- SQL saved tasks keep a default value and type per placeholder and run them as a bound statement.
- The query workbench remembers the last-run values per saved query in `<data_dir>/query-parameters.json`.
- Binding moves to `db_pro_core::domain::query::parameter_binding`, shared by both, with
  PostgreSQL, MySQL and SQLite tests.

Out of scope: parameterized multi-statement scripts, modal prompt (the inline panel stays).
