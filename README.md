Macaulay3
=========

Macaulay3 is a system for computing in commutative algebra, algebraic geometry
and related fields. It is based on the Macaulay2 computer algebra system originally
written by Dan Grayson and Mike Stillman, with contributions from David Eisenbud.
Users are writing packages for the system, and some are contributing source
code. Their web page [Macaulay2.com](https://macaulay2.com/) has more details.

The interpreter level of Macaulay2 is written in a bespoke language d.
The interpreter level of Macaulay3 is written in rust. The typical user
should not notice any difference between Macaulay2 and Macaulay3.

The structure of this directory is as follows:

* `M3`: contains everything needed by a user to build Macaulay3.

See `CITATION.cff` for information about citing Macaulay3.

### Contributions

Contributions to the code of Macaulay3 are welcome.
The source code is available via our GitHub [repository](https://github.com/trevorkarn/M3),
where you can also report bugs via the [issue tracker](https://github.com/trevorkarn/M3/issues).
For brief instructions, see [here](https://github.com/Macaulay2/M2/wiki/Git-for-Macaulay2-Contributors), making changes to M3 where appropriate.

To start working on an existing github "issue", volunteer to work on it, so
you can get "assigned" to the issue, thereby preventing duplication of
effort.

To make a contribution, submit a "pull request" on github.  If the
contribution involves changing an existing package in a non-trivial way, we
will normally contact the authors to get their approval of the change.  If a
new package with mathematical content is submitted, it will normally be
accepted if it can be installed with `installPackage` and the tests pass as
determined by `check`, in the latest version of Macaulay2.

### Copyright

Copyright (C) 1993-2026 [The Macaulay2 Authors](
https://github.com/Macaulay2/M2/wiki/The-Macaulay2-Authors)

Copyright (C) 2026 [The Macaulay3 Authors](
https://github.com/trevorkarn/M3/wiki/The-Macaulay3-Authors)

This program is free software; you can redistribute it and/or modify
it under the terms of the GNU General Public License as published by
the Free Software Foundation; either version 2 of the License, or
(at your option) any later version.

This program is distributed in the hope that it will be useful,
but WITHOUT ANY WARRANTY; without even the implied warranty of
MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE.  See the
GNU General Public License for more details.

You should have received a copy of the GNU General Public License along
with this program; if not, see https://www.gnu.org/licenses/.

Macaulay2 binaries are licensed under GPL-3.0 due to linking with LGPL-3.0 libraries (FLINT, MPFR).
See https://www.gnu.org/licenses/gpl-faq.html#AllCompatibility
