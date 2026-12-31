# Claude UI

Personal native desktop GUI for Claude Code, built with Rust and [GPUI](https://gpui.rs/). It talks to Claude Code over the Agent Client Protocol (ACP).

## Requirements

- Rust stable (MSVC toolchain on Windows, with Visual Studio C++ build tools and the Windows SDK)
- `git` on PATH
- Claude Code logged in, and the ACP adapter `@agentclientprotocol/claude-agent-acp` (found on PATH as `claude-agent-acp`, or run through `npx`)

## Build and run

```sh
cargo run -p claude-ui      # the app
cargo test -p domain        # fast domain tests
cargo test -p claude-ui     # UI and adapter tests, without opening windows or using quota
cargo test -p claude-ui --test acp_adapter -- --ignored   # two short turns with the real adapter
```

## Install

Each [release](https://github.com/GenarLoya/claude-ui-acp/releases) has the installers. The app also needs `git`, Node.js and Claude Code, as above.

- **Arch Linux**: put `PKGBUILD` and the `.tar.gz` in one folder, and run `makepkg -si` there.
- **Debian and Ubuntu**: `sudo apt install ./claude-ui_<version>_amd64.deb`
- **Other Linux**: make the `.AppImage` executable and run it.
- **Windows**: run the `-setup.exe`. It is not signed, so SmartScreen asks first: choose "More info" and then "Run anyway".

## Make a release

1. Set `version` in `Cargo.toml`, run `cargo check` so that `Cargo.lock` follows, and commit both.
2. Push a tag with that version: `git tag v0.0.1 && git push origin v0.0.1`.

The Release workflow then builds the installers and publishes them. Run by hand, it only builds them. To build them locally, install `cargo-packager` and run `cargo build --release -p claude-ui && cargo packager --release -p claude-ui --formats deb,pacman`.

The icon is the picture of a bot named "Claude UI": `cargo run -p domain --example app_icon`.

## Locked versions

`gpui-component` pins an exact `gpui` version, so upgrade them together.

| Crate | Version |
| --- | --- |
| `gpui` | 0.3.0 |
| `gpui_platform` | 0.3.0 |
| `gpui-component` | 1.0.0 |
| `agent-client-protocol` | 5.9.0 |

## Spikes

```sh
cargo run -p claude-ui --example editor_spike -- <file.rs>
cargo run -p claude-ui --example acp_spike -- <session-folder> <output-folder> [prompt]...   # runs a Claude turn for each prompt and allows what it asks
cargo run -p claude-ui --example chat_view -- <session-folder> <prompt>   # shows one real turn in the app window
```

`chat_gallery` shows made-up turns, to look at the chat without using quota:

```sh
cargo run -p claude-ui --example chat_gallery -- [start|calls|work|waiting|empty] [light]
```

The ACP spike uses `CLAUDE_UI_ACP_ADAPTER` as the adapter path when it is set.
