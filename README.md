# webrtcsrc hangs when it stops

Reproduces https://gitlab.freedesktop.org/gstreamer/gst-plugins-rs/-/work_items/853

`Signaller::stop()` in `net/webrtc/src/signaller/imp.rs` can deadlock, so setting `webrtcsrc` to
`NULL` never returns. `webrtcsink` uses the same signaller.

The test in [tests/stop_deadlock.rs](tests/stop_deadlock.rs) runs `webrtcsrc` with a minimal
signalling server that never stops sending `peerStatusChanged` messages, and stops it once it's
connected. It does that up to 100 times, and fails if stopping takes over 10 seconds.

## Run it

It needs Rust 1.92 or newer, and the development packages of GStreamer, gst-plugins-base and
gst-plugins-bad:

```
cargo test
```

Or with Docker:

```
docker build -t webrtc_deadlock_repro .
docker run --rm webrtc_deadlock_repro
```

It uses gst-plugins-rs `main` as of 2026-12-29 (`f33d0037`), and usually hangs in the first few
runs:

```
run 1 of 100: webrtcsrc didn't stop within 10s
```

## Make it hang every time

[sleep.patch](sleep.patch) adds a one second sleep to `stop()` while the state is locked, so that the
receive task always gets a message during that time. The first run hangs every time then:

```
git clone https://gitlab.freedesktop.org/gstreamer/gst-plugins-rs ../gst-plugins-rs
git -C ../gst-plugins-rs checkout f33d0037d2f02a73a176a39671846ad0066d21d0
git -C ../gst-plugins-rs apply "$PWD/sleep.patch"

cargo test --config 'patch."https://gitlab.freedesktop.org/gstreamer/gst-plugins-rs".gst-plugin-webrtc.path="../gst-plugins-rs/net/webrtc"'
```

Or with Docker, after the same `git` commands:

```
docker run --rm -v "$PWD/../gst-plugins-rs:/gst-plugins-rs" webrtc_deadlock_repro \
  cargo test --config 'patch."https://gitlab.freedesktop.org/gstreamer/gst-plugins-rs".gst-plugin-webrtc.path="../gst-plugins-rs/net/webrtc"'
```

To check the fix with the sleep, apply both patches, fix.patch first, and run the same command again:

```
git -C ../gst-plugins-rs checkout .
git -C ../gst-plugins-rs apply "$PWD/fix.patch"
git -C ../gst-plugins-rs apply "$PWD/sleep.patch"
```

All 100 runs pass then. That takes about 2 minutes because of the sleep.

## Cause

`stop()` [locks the state](https://gitlab.freedesktop.org/gstreamer/gst-plugins-rs/-/blob/f33d0037d2f02a73a176a39671846ad0066d21d0/net/webrtc/src/signaller/imp.rs#L764)
and keeps it locked while it waits for the send and receive tasks to finish. If the receive task is
handling a message, it
[waits for the same lock](https://gitlab.freedesktop.org/gstreamer/gst-plugins-rs/-/blob/f33d0037d2f02a73a176a39671846ad0066d21d0/net/webrtc/src/signaller/imp.rs#L406).
That blocks the only thread of the plugin's tokio runtime, so neither task can finish.

The threads when it hangs, shortened:

```
Thread "tokio-rt-worker":
  std::sync::Mutex<signaller::imp::State>::lock
  signaller::imp::Signaller::handle_message          signaller/imp.rs:406
  signaller::imp::Signaller::connect::{async_block}  signaller/imp.rs:254

Thread calling set_state(Null):
  tokio::runtime::Runtime::block_on
  signaller::imp::Signaller::stop                    signaller/imp.rs:779
  webrtcsrc::imp::BaseWebRTCSrc::maybe_stop_signaller
  webrtcsrc::imp::BaseWebRTCSrc::unprepare
  webrtcsrc::imp::BaseWebRTCSrc::change_state
```

## Fix

[fix.patch](fix.patch) makes `stop()` take the task handles out of the state and unlock it before
waiting for them. To run the test with it:

```
git clone https://gitlab.freedesktop.org/gstreamer/gst-plugins-rs ../gst-plugins-rs
git -C ../gst-plugins-rs checkout f33d0037d2f02a73a176a39671846ad0066d21d0
git -C ../gst-plugins-rs apply "$PWD/fix.patch"

cargo test --config 'patch."https://gitlab.freedesktop.org/gstreamer/gst-plugins-rs".gst-plugin-webrtc.path="../gst-plugins-rs/net/webrtc"'
```

Or with Docker, after the same `git` commands:

```
docker run --rm -v "$PWD/../gst-plugins-rs:/gst-plugins-rs" webrtc_deadlock_repro \
  cargo test --config 'patch."https://gitlab.freedesktop.org/gstreamer/gst-plugins-rs".gst-plugin-webrtc.path="../gst-plugins-rs/net/webrtc"'
```

All 100 runs pass then.
