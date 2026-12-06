# Claw Launcher: source code

Full-screen, controller-first game launcher for the **MSI Claw 8 AI+** on Windows 11.

**Screenshots, features and downloads: [claw-launcher-releases](https://github.com/Pyresoul/claw-launcher-releases)**

A private hobby project, written with the help of AI (Claude) and tested on a single device. Not affiliated with MSI.

## What it does to your device

- **The launcher and your games run without admin rights.** Four scheduled tasks run with admin rights, because Windows requires it. Each accepts only the request listed here:

  | Task | What it does | Code |
  |---|---|---|
  | `ClawLauncherFan` | sets one of three fan levels | `fantask.rs`, `fan.rs` |
  | `ClawLauncherBattery` | sets the charge limit to 60, 80 or 100 % | `battery.rs` |
  | `ClawLauncherStats` | measures FPS and CPU temperature | `stats.rs` |
  | `ClawLauncherMsiRepair` | restarts MSI's background service when it hangs | `msirepair.rs` |

- **Fan, power, charge limit and the Claw button are locked to the Claw 8 AI+ A2VM** (`device.rs`). How these interfaces work: [docs/hardware.md](docs/hardware.md).
- **Network:** covers and game info (Steam, libretro, and SteamGridDB with your own key), emulator downloads you start yourself, checks for new emulator versions, and its own updates. No telemetry, no account.
- It starts with Windows. You can turn that off in the settings.
- The uninstaller removes the scheduled tasks.

All Rust files are in `launcher/src-tauri/src`, the interface is in `launcher/src`.

## Check a download

Installers for version tags are built by [GitHub Actions](.github/workflows/build.yml), not on a private PC. GitHub signs a record of which commit each file came from. With the [GitHub CLI](https://cli.github.com):

```
gh attestation verify ClawLauncher_X.Y.Z_x64-setup.exe --repo Pyresoul/claw-launcher
```

This proves where the file came from, not that the code is free of mistakes. Versions up to 0.1.6 were built before this existed and have no such record.

The installer has no Microsoft certificate, so Windows may warn about an unknown publisher. Updates inside the launcher are additionally checked against a signing key that is not stored on GitHub.

## Build it yourself

You need Windows 11, [Node.js 24](https://nodejs.org), [Rust](https://rustup.rs) and the Visual Studio C++ build tools.

```
cd launcher
npm ci
npm run tauri build -- --config src-tauri/tauri.ci.json
```

The installer ends up in `launcher/src-tauri/target/release/bundle/nsis`. Tests: `npm test`, and `cargo test --lib` in `launcher/src-tauri`.

Code comments are in English. The backend's messages are German and get translated in `launcher/src/lib/i18n.svelte.ts`.

## License

[MIT](LICENSE)
