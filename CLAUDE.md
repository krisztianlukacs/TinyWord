# TinyWord

## Build output: clean up after building

Disk space on this machine is very tight. After a build is done (and the result
has been tested), run `cargo clean` to delete `target/`. Longer rebuilds are fine;
a full disk is not. Don't leave `target/debug` or `target/release` lying around.

`bundle.sh` / `deploy.sh` copy the binary into `TinyWord.app`, so `target/` can be
cleaned right after them.
