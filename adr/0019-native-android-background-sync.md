# ADR 0019: Keep Android background sync independent of the window

## Context

Android's existing job scheduler runs short sync passes after the app
leaves the screen. The native interface needs the same opportunity. Opening
a second database through the native worker would create independent sync
queues and clear the directory that holds in-flight files.

## Decision

Use Android's persisted job with the existing 15-minute interval and
network, battery and storage constraints. Android decides the actual start
time. Skip a scheduled pass when the window has focus.

Initialize the Rust decoder, certificate verifier and Android Keystore
bridge from the application context. The native window and job borrow
the same library and database state inside the process. A file lock excludes
other processes until the last owner releases its library. The window
takes over the favorites queue when a pass already owns it. A stopped job
drops its pass. Imported files and completed transactions remain available
to the next pass.

The scheduled pass uses the existing Android core refresh for favorites,
subscriptions and device sync. It resumes transfers of originals on an
unmetered connection. The preview uses its separate application identity
and library.

Loading the shared native library starts Makepad's Android startup threads.
The app thread waits for an Activity. In a cold job on the test emulator,
it used CPU briefly after the pass completed, then stopped getting CPU when
Android froze the cached process.

## Alternatives considered

- Run timers in the window. Android can suspend the window or terminate
  its process, so these timers cannot restart the app for background work.
- Create a second database opening for the job. The live window and job
  would hold separate queues and could remove each other's temporary files.
- Keep a separate job process. Sharing the current job state with a warm
  window would then require coordination across process boundaries.
