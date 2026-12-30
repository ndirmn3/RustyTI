# RustyTI

A small, fast Windows 10/11 app for managing a TI-84 Plus CE family graphing calculator over USB. It does what you'd use TI Connect CE for: browse, send and save files, take screenshots, back up and restore. It also includes TI-BASIC and C editors. Written in Rust with egui.

RustyTI is not affiliated with or endorsed by Texas Instruments.

## Features

- **Connection**: finds the calculator automatically when it's plugged in, reconnects after unplugging, and shows its model, OS version, memory and status.
- **Files**: list programs, apps, AppVars, lists, matrices, strings, pictures, images and other variables. You can search, sort, multi-select (Ctrl-click picks single items, Shift-click picks a range, Ctrl+A picks all), and filter by type.
  - **Send**: send `.8x*` / `.8c*` files and Flash apps (`.8ek`) with the toolbar, Ctrl+O, or drag-and-drop from Explorer. You choose RAM or Archive (Archive by default; this can be changed in Settings). When a file already exists, you choose Replace / Skip / Cancel, with "do this for all".
  - **Save to PC**: save one file or many to a folder.
  - **Manage**: rename (programs, AppVars, named lists), delete, and move between RAM and Archive.
- **Live screen**: 320×240 view of the calculator screen, with pause, 1×/2×/3× zoom, Save PNG and Copy.
- **Backup & restore**: back up everything to a zip of standard TI files plus `manifest.json`, by default in `%LOCALAPPDATA%\RustyTI\Backups`. Restore from a backup zip or from loose TI files, keeping each item's RAM/Archive location. Before restoring, it lists the files already on the calculator and lets you skip them (the default), replace them, or cancel. Right-click a backup to rename or delete it.
- **Calculator info**: model, OS and boot versions, hardware version, RAM and Archive use, battery state, Python/exact-math capability, file counts, installed apps, and diagnostics (USB port and driver state, recent link events, "Copy diagnostics").
- **TI-BASIC editor**: open a program from the calculator or a `.8xp`, or start a new one. Edit it as text with syntax colors and a searchable token catalog; typing `->` becomes `→`. Then Save .8xp or Send. Protected programs open read-only.
- **Viewer** for compiled (assembly/C) programs and AppVars: type, size, header and hex dump.
- **C editor**: edit `.c`/`.h` files with syntax colors. Build & Send runs your installed [CEdev](https://ce-programming.github.io/toolchain/) toolchain (`make`) on the project and sends the resulting `.8xp`. CEdev isn't bundled.
- **Settings**: System/Light/Dark theme, default send location, screen zoom, automatic update checks (with a Check for updates button), backup folder, and CEdev folder.
- **Updates**: checks this repository's GitHub releases (pre-releases included) at launch and then daily, shows a notice when a newer version is out, and installs it only when you click Update.

## Install

Download `RustyTI-Setup-x64.exe` from [Releases](https://github.com/ndirmn3/RustyTI/releases) and run it. It installs for your Windows account only, so no admin rights are needed. It adds a Start menu entry and appears in **Settings › Apps › Installed apps** with an Uninstall option. Uninstalling leaves your backups in `%LOCALAPPDATA%\RustyTI`.

### First connection: USB setup

Windows has no driver for the calculator unless TI Connect CE is installed. RustyTI uses **WinUSB**, Microsoft's driver that's built into Windows: nothing is downloaded and no certificate is added. The first time you plug the calculator into a USB port, RustyTI shows **Set up this USB port**. Windows then asks for permission once. The calculator has no USB serial number, so Windows treats each physical USB port separately, and each port you use needs this once. If the calculator is plugged in during install, the installer offers to do it on its last page.

If TI Connect CE's driver is already installed for that port, RustyTI can't use the port until you set it up for WinUSB. After that, TI Connect CE can't use it until its driver is reinstalled.

## Build from source

Requires Rust (stable, MSVC toolchain) and, for the installer, [Inno Setup 6](https://jrsoftware.org/isinfo.php).

```powershell
cargo test
cargo run --release
.\release.ps1        # tests, builds, and writes ..\releases\RustyTI-Setup-x64.exe
```

`release.ps1` puts build output in `..\target` so this folder stays free of artifacts.

With a calculator connected (and RustyTI closed), a debug build can run a hardware self-test. It goes through every command using only its own scratch files (the program `RTITEST`/`RTITEST2`, the AppVar `RTIAV`/`RTIAV2` and the list `RTIL`/`RTIL2`), which it creates and deletes. If an earlier run was interrupted, add `--cleanup` to remove what it left:

```powershell
cargo run -- --selftest --cleanup
```

## Web version

The same app also runs in a browser: it's built to WebAssembly and talks to the calculator over WebUSB. `web.ps1` builds it into `..\pages`, a static site you can host anywhere that serves HTTPS, such as Cloudflare Pages.

- It works in Chrome, Edge and Opera on a computer. Firefox, Safari and phone browsers don't support WebUSB.
- The first time, click **Connect calculator** and pick it from the browser's list. After that it connects automatically on that site.
- On Windows the browser can only reach the calculator through the WinUSB driver. Set the port up once with the Windows app (or [Zadig](https://zadig.akeo.ie/)). While TI Connect CE's driver is on the port, the browser can't use it.
- Differences from the Windows app: no update checks, no backup folder (a backup downloads as a zip, and you restore by picking one), no data folder and no C builds. Saved files go to the browser's downloads. Settings are kept in the browser.

To build it you need the WebAssembly target and a `wasm-bindgen` that matches the version in `Cargo.lock`:

```powershell
rustup target add wasm32-unknown-unknown
cargo install wasm-bindgen-cli --version 0.2.130
.\web.ps1
```

To host it on Cloudflare Pages, open **Workers & Pages › Create › Pages › Upload assets** in the dashboard and upload the `pages` folder. No build command is needed. With Wrangler it's `npx wrangler pages deploy ..\pages --project-name rustyti`. The `_headers` file in it allows the page to use USB.

## Layout

| Path | What |
|---|---|
| `src/link.rs` | DUSB transport: raw and virtual packets, buffer negotiation, acknowledgements |
| `src/calc.rs` | Calculator commands: parameters, file list, send, receive, delete, rename, screenshot |
| `src/device.rs` | Background task that owns the USB link, runs jobs and handles plug/unplug |
| `src/rt.rs` | Small async helpers so the same USB code runs on a thread (Windows) or in the browser |
| `src/host.rs`, `src/web.rs` | Opening and saving files on each platform, and the browser-only pieces |
| `src/driver.rs` | Finds the calculator in Windows' device list and installs the inbox WinUSB driver |
| `src/files.rs` | `.8x*` variable files and `.8ek` Flash app files, and name conversion |
| `src/tokens.rs` | TI-BASIC tokenizer and detokenizer (table in `assets/tokens.tsv`) |
| `src/backup.rs` | Backup zips |
| `src/update.rs` | Update check and install |
| `src/ui/` | The window: files, screen, backup, info, settings, editors |
| `installer/RustyTI.iss` | Inno Setup script |
| `web/` | The web page and headers that `web.ps1` copies into `..\pages` |
| `scripts/` | Regenerate the token table and the icon |

## Credits

- Protocol behaviour was studied from [tilibs](https://github.com/debrouxl/tilibs) (libticalcs2, libtifiles2; GPL). Its code was used as a reference only and is not included.
- The TI-BASIC token table is generated from the TI-Toolkit token sheet shipped in [tivars_lib_cpp](https://github.com/adriweb/tivars_lib_cpp) (MIT, © Adrien "Adriweb" Bertrand).
- UI style and helpers come from Rustclip.

## Limitations

- Only TI-84 Plus CE family calculators (USB ID 0451:E008) are supported. Older TI-84 Plus/TI-83 Plus models aren't.
- OS updates aren't supported, and `.8eu` files are refused.
- Groups (`.8cg`) are sent as one group variable, not unpacked.
- Battery: the CE reports only "enough / low" and whether it's on USB power, not a percentage.
- The C editor builds only CEdev projects (a folder with a `makefile`).
- The CE ignores the protocol's rename and move commands, so RustyTI renames by copying under the new name and deleting the old one. It moves between RAM and Archive by sending the file again with the other location. Before a move, a copy is saved to `%LOCALAPPDATA%\RustyTI\Recovery` and removed once the move worked.
- In the TI-BASIC editor, a token that would read back as a different token (for example the letters `B` `L` `U` `E` next to each other, which would become the color token `BLUE`) is shown as its hex value in `«»`, so saving never changes the program.

## License

MIT. See [LICENSE](LICENSE).
