# pulse_core

Plain data and logic for PulseReader: log lines and their order, filters, projects, levels, times and problems. It also has the traits that log files, formats, servers and saved settings implement.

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
