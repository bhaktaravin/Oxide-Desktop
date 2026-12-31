# Oxide Desktop

A small desktop environment simulation written in Rust with [egui](https://github.com/emilk/egui). It has draggable, snapping windows, a taskbar, a Start menu and a handful of working apps, all drawn inside a single native window.

It is not a real shell or compositor: it doesn't manage your system's windows or replace your desktop.

![Oxide Desktop demo: launching Notepad from search, snapping windows side by side, and changing the wallpaper and accent colour](docs/demo.gif)

**[Try it in your browser](https://bhaktaravin.github.io/Oxide-Desktop/)**. The demo uses files kept in memory and simulated system stats, because browsers can't access the real ones.

## Features

**Desktop**

- Move, resize, minimise, maximise and restore windows
- Snap windows to halves, quarters or full size, with a live preview while dragging
- Taskbar with running-app indicators and a clock
- Start menu with search
- Dark and light themes, six accent colours and four wallpapers, remembered between runs

**Apps**

| App | What it does |
| --- | --- |
| Notepad | Opens, edits and saves text files, and asks before discarding unsaved changes |
| Calculator | Works with the mouse or keyboard |
| File Explorer | Browses your real files, with icons by file type, and opens text files in Notepad |
| Task Manager | Graphs CPU and memory use over the last minute, and lists the processes using the most memory |
| Settings | Changes the theme, accent colour and wallpaper |
| About | Describes the project |

In the desktop version, Notepad reads and writes real files on your computer. It opens UTF-8 text files up to 2 MB.

## Run it

You need a recent stable [Rust toolchain](https://rustup.rs).

```sh
git clone https://github.com/bhaktaravin/Oxide-Desktop.git
cd Oxide-Desktop
cargo run --release
```

To run the browser version locally, install [trunk](https://trunkrs.dev), then:

```sh
rustup target add wasm32-unknown-unknown
trunk serve
```

## Controls

| Action | How |
| --- | --- |
| Open an app | Double-click its desktop icon, or use the taskbar or Start menu |
| Snap a window | Drag its title bar to a screen edge or corner |
| Unsnap a window | Drag it away by the title bar |
| Maximise or restore | Double-click the title bar |
| Launch from search | Open Start, type a name, press Enter |
| Save in Notepad | Ctrl+S (Cmd+S on macOS) |
| Clear the calculator | Esc, Delete or C |

## How it works

egui redraws the whole interface every frame, and Oxide Desktop builds its own window manager on top. It tracks each window's position, stacking order and snap state, and draws the title bars, icons, graphs and wallpapers itself. There are no image assets.

Most of the code is in [`src/main.rs`](src/main.rs). [`src/platform`](src/platform) holds the parts that differ between the desktop and browser versions: files and system stats. It uses [`eframe`](https://crates.io/crates/eframe) for the window, [`sysinfo`](https://crates.io/crates/sysinfo) for system stats and [`chrono`](https://crates.io/crates/chrono) for the clock.

## Tests

```sh
cargo test
```

Besides unit tests, the suite runs the whole desktop without a display and sends it simulated mouse and keyboard input to check dragging, snapping, search and the unsaved-changes prompts.

## Roadmap

- [ ] Window animations

## License

[MIT](LICENSE)
