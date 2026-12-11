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

Two candidate production database designs remain unimplemented:

* A custom SQLite VFS can anchor file opens and sidecars to a secured directory
  handle. It must also implement SQLite's locking, sync, shared memory and
  recovery contracts correctly; link checks alone are insufficient.
* A single storage process can own an access-controlled private directory and
  expose a narrow IPC interface. Its ACL must exclude untrusted writers, its
  process lock must cover the database and all sidecars, and crash recovery
  must be tested. Processes with equivalent credentials remain in the threat
  model unless the OS isolation actually excludes them.

Both candidates require tests that replace path components and database,
rollback-journal, WAL and shared-memory names concurrently on Windows and
Linux, including multiple processes and crash/restart during commit. Neither
candidate justifies enabling the receiver without a separate security review.

`pc/rust-core/src/synthetic_storage.rs` experiments with one SQLite connection
and a cooperative exclusive directory lock in a disposable directory. The lock is
held for the connection lifetime and a second cooperating process is rejected;
WAL recovery after a forced process exit is tested. This is not exclusive access
against noncooperating software: a separate-process test deliberately opens
the database directly and successfully writes while the owner holds its lock.
An OS-protected private directory and the identity/ACL boundary are not yet
implemented. Static sidecar type checks have a check/use race and do not protect
against an attacker replacing path components. The experiment is feature gated,
is not connected to the receiver and must not be used with actual data.
The synthetic original writer checks a hash, flushes a staged file and links it
without replacing an existing original. A complete stage can be retried; an
incomplete stage is retained and refused. The stage remains even after success.
There is no directory-sync guarantee or crash journal, and the experiment is
memory-buffered and limited to 16 MiB. It is not a durable upload acknowledgement
or a streaming production implementation.

For an ordinary local installation, a candidate trust boundary is a dedicated
per-user directory owned by the app account with no write access for other
untrusted accounts; the app alone cooperatively opens it and all its SQLite
files. A noncooperating process running as that same user, an administrator,
filesystem filters and a compromised OS are outside this boundary. The actual
Windows ACL and inheritance must be established and checked; this has not been
implemented or tested. If the boundary cannot be established, fail closed.
Existing personal folders must not be silently converted into this directory.

Within that boundary, keep verified original WAV data independently from the
SQLite index: create a new destination without overwrite, verify size and hash,
flush it and its metadata before acknowledging an upload, and retain enough
recovery state to reconstruct the index after a crash. A database failure must
not delete the original or acknowledge an incomplete recording. This is a
required design, not a guarantee provided by the current receiver. Test each
interruption point, no-space condition, duplicate, and database rebuild before
connecting a real device.

The synthetic receiver limits a new recording to 1 GiB, unfinished recordings
to 128 and their declared total to 4 GiB. It reserves 64 MiB plus the remaining
declared upload bytes when checking available disk. Space checks are advisory:
other processes can consume space after the check. Unknown or damaged partials
block new uploads and are never removed by quota handling. There is no automatic
expiry or deletion; even very old partials remain available for recovery.
Hash-mismatched complete fixture uploads are hard-linked into `.quarantine`,
verified again, and only then detached from the active partial path. Recovery
state permits retry after interruption. There is no quarantine retention limit;
the free-space check is advisory, and no directory-sync or hostile-path guarantee
exists. Failed quarantine preserves the partial and returns 503. This remains
synthetic-only and must not be interpreted as power-loss-safe storage.

There is no production listener. A feature-gated synthetic listener binds only
an ephemeral IPv4 loopback port, caps active worker connections, and applies
one absolute network-I/O deadline across TLS handshake, headers, body and reply.
It uses test-supplied certificates and disposable receiver fixtures. Tests cover
stalled handshakes, slow headers, admission after timeout and shutdown with an
unfinished recording. It is not linked to the native GUI or real devices.
The deadline cannot interrupt a blocked filesystem operation or processing step;
a stuck worker can delay shutdown and retain a connection slot. Production use
still requires cancellation, robust worker supervision and tests for saturation,
disk stalls and crashes. SQLite, token directory permissions and recording path
races remain unsafe, and the normal receiver constructor remains disabled.

An experimental Windows test opens each parent without delete sharing and
confirms another process cannot rename it to substitute a junction while the
handles remain open (CI 48789096515). This only covers rename-based replacement.
Microsoft documents that delete sharing controls rename access, while a
separate `FSCTL_SET_REPARSE_POINT` can change a reparse point with write-data
or write-attributes rights. Effective ACLs, direct FSCTL mutation, and database
sidecars have not been verified. See:
https://learn.microsoft.com/en-us/windows/win32/api/fileapi/nf-fileapi-createfilea
https://learn.microsoft.com/en-us/openspecs/windows_protocols/ms-fsa/4aeefef8-92c3-4abc-af7a-a610caf8a165
