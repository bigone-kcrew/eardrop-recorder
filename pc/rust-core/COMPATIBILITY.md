# Experimental receiver compatibility

The Rust fixture receiver is disabled for normal use and is not connected to a
device. When the bytes of a finished upload fail their SHA-256 check, it returns
422 and preserves those bytes under `.quarantine` before permitting a fresh
upload from offset zero. The legacy Python receiver deletes the bytes instead.

The fixture records recovery state before linking the bad file and resumes an
interrupted quarantine on the next start. If quarantine fails, it keeps the
partial and returns 503. There is no automatic deletion of quarantined data.
This is still an experiment: path races, directory sync and power-loss durability
are not solved. A real device and its response to 422/503 have not been tested;
do not enable real uploads based on these fixture results.

## Synthetic single-owner store

The experimental constructor `new_for_synthetic_store` accepts one existing
directory for disposable fixtures. A cooperative lock stays held from startup
recovery until the receiver closes. Recordings, tokens, the partial directory,
and the SQLite catalog all use paths within that directory.

When a verified upload finishes, its partial-state JSON also acts as the
publication journal. Before exposing either final file the receiver records
the exact metadata (including the assigned receive time), recording ID, size
and digest. It publishes metadata without replacing any file, hard-links the
verified WAV on the same volume, commits the SQLite registration, then removes
the partial and finally the journal. Reopening the store replays pending
intents. Conflicting content leaves the originals and intent available for
inspection. Recovery after process termination needs no request from the device.

Use a private local directory with hard links and one cooperating writer.
Windows reparse-point checks occur before opening files. They cannot prevent a
different process running under the same account from changing a path later.
An administrative process can also bypass the cooperative lock. This experiment
does not configure or validate a Windows DACL. The crash tests kill processes
at publication boundaries. Write caches and interrupted electricity require
separate filesystem and hardware verification. The normal receiver remains
disabled.

## Explicit LAN transport preview

The separate, default-off `experimental-lan-receiver` feature connects one TLS
listener to the journaled store. Its caller supplies an existing dedicated
directory, certificate/key, and a specific local IPv4 interface and port.
Loopback, RFC 1918, and link-local addresses are accepted. A wildcard or public
address, invalid TLS identity, missing or invalid token store, or an active
store owner fails startup. One request per TLS connection, four concurrent
connections, and a 30-second network deadline bound the listener. Radios, user
files and public interfaces are not needed for its loopback integration test.

The caller must provision the private directory and pass its actual certificate
fingerprint to the recorder. Tokens are currently scoped to mode; simultaneous
independent devices in the same mode need separate ownership before sharing a
store. Directory ACL verification and revocation/pairing UI are still pending.
The app does not enable this feature by default.
