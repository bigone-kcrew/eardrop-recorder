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
