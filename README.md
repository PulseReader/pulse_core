<p align="center">
  <img src="docs/logo.svg" alt="PulseReader logo" width="96">
</p>

<h1 align="center">pulse_core</h1>

<p align="center">The shared types and rules behind <a href="https://github.com/PulseReader/pulse_app">PulseReader</a>, a log file viewer.</p>

<p align="center">
  <img src="https://raw.githubusercontent.com/PulseReader/pulse_app/main/docs/viewer.png" alt="PulseReader's log viewer, built on this crate" width="80%">
</p>

Plain data and logic for PulseReader: log lines and their order, filters, projects, levels, times and problems. It also has the traits that log files, formats, servers, cloud storage and saved settings implement, and reads cloud addresses such as `s3://bucket/folder`.

It has no threads, files, network or GPUI.

```toml
[dependencies]
pulse_core = { git = "ssh://git@github.com/PulseReader/pulse_core.git", branch = "main" }
```

Every PulseReader crate must use exactly this line. If one uses a different address, branch or tag, Cargo treats it as a second crate and the types stop matching.

`src/model` is a copy of the `model` folder in PulseReader-Design. Until that crate uses `pulse_core`, a change to one has to be made in both.

```sh
cargo test
```
