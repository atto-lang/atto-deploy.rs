# Checking a deploy store against crashes

A program with a store runs its promoted version again after a restart. `atto-deploy-crash` (in `crash/`) checks that this
holds whenever the process or the power fails, at every point between two operations on the store. It works with
any program that has an `atto-deploy` endpoint. The tests of atto-source.llvm, atto-source.net and atto-source.java use it.

```
cp -Rp store before
atto-deploy-crash record --store store --trace trace -- ./program ...
# deploy to the program with atto-deploy, then kill it
cp -Rp store after
atto-deploy-crash check --before before --trace trace --after after --cohort pricing -- ./program --socket {socket} --store {store}
```

- **`record`** runs the program with a small library loaded into it (`crash/src/trace.c`), on Linux and macOS. That writes down each
  change to the files of the store, each flush, and each reply of the endpoint.
- **`check`** works out everything that the disk can hold after a failure at each point, and starts the real program on every
  such directory. The program must then run the version that the last reply named in `after_restart`. If a change was going on,
  the version after that change is right too.

Exit status 0 is good, 1 means that a version was lost, and 2 that the check could not be made.

## What a failure can leave

- Written data is certain once its file was flushed (`fsync`, or opened with `O_SYNC`). Until then all of it, half of it or none
  of it can be there, or zeros in its place.
- A new, renamed or removed name is certain once the directory was flushed. Until then each of them can be there without the
  others.

That is what POSIX promises. Most file systems keep more. A killed process leaves everything, which is one of the cases.

## Can the check itself be wrong?

- It replays the trace and compares the result with `after`. If the library missed an operation, the check fails with status 2.
- `--ignore-flush N` takes the Nth flush to do nothing. The check should then fail for every flush that matters, and the
  tests of all three compilers try that with the flush of an image.

## Limits

- A disk that reports a flush too early is not covered. On macOS, a plain `fsync` leaves data in the cache of the disk, and the check
  accepts it.
- Crashes during the check's own starts are not followed by another crash.
- Write errors, such as a full disk, are not covered.
- `after_restart` in a reply without a `cohort` line counts for `--cohort`, so a recorded run must change only that cohort.
- The store must be one directory without subdirectories, and the library knows the usual system calls for files, not `mmap` or `io_uring`.
