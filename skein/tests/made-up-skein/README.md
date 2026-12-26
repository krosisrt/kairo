A made-up Skein, for the import (docs/one-app/PLAN.md §10). Nothing here is anyone's real data.

- `1.1/`: what Skein 1.1.0 kept. `1.2/`: what 1.2.0 adds; put it over a copy of `1.1/`.
- `skein.sql` makes `skein.db`: the tables are those of the tags `v1.1.0` and `v1.2.0`, word for word.
- `ssh/` is the ssh folder those hosts come from.

`ci/made-up-skein.sh <version> <folder>` puts one together, for the tests in the app and to try the import by hand.
