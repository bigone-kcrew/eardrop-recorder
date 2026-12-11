# Experimental receiver storage guard

The normal receiver constructor always fails without creating any files. The
`synthetic-receiver-tests` feature exposes a constructor only for disposable test
directories; it must never be enabled in an application or connected to a real
listener. The guard is not a production receiver security boundary.

The guard holds a directory capability obtained by walking every root component
without following links. It permits only single-component reads with no-follow
and creation without replacing an existing name. It holds a nonblocking
cross-process lock until dropped. Tests use only temporary files; Windows tests
require a real junction and fail if the junction cannot be created.

The lock is cooperative: it does not stop unrelated software from modifying,
renaming or removing files. Authentication reads use a pinned parent directory,
no-follow open and a size limit, but cannot prevent mutation or hard-link attacks
by another principal with write access to the token directory. The fixture
receiver still reopens recording paths, partial uploads and SQLite by ordinary
paths. SQLite's `SQLITE_OPEN_NOFOLLOW` rejects a linked database filename on
Linux, but did not reject one in Windows CI (run 48787736891). A preliminary
metadata check also rejects a static link, but is racy and is not a security
boundary. SQLite and its journal/WAL are not protected by the guard. Neither
check establishes safe parent traversal or sidecar handling. SQLite documents the flag
at https://www.sqlite.org/rescode.html#cantopen_symlink and its VFS interface at
https://sqlite.org/vfs.html.
Windows reparse-point and concurrent replacement behavior has not been proven
for those operations. Hostile local users, noncooperative processes, filesystem
replacement and arbitrary external writes are therefore outside the guarantees.
Do not use the experimental receiver with real data or a network listener.

Production enablement requires handle-relative access throughout, an explicitly
secured SQLite strategy covering sidecar files, token protection, safe recovery
and adversarial concurrency tests on supported platforms. Do not infer these
properties from the standalone guard tests.
