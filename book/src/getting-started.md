# Getting Started

## Windows

Install these programs from PowerShell:

```powershell
winget install -e --id Git.Git
winget install -e --id Google.Protobuf
winget install -e --id Python.PythonInstallManager
winget install -e --id Microsoft.VisualStudio.2022.BuildTools --override "--wait --passive --add Microsoft.VisualStudio.Workload.VCTools --includeRecommended"
winget install -e --id Rustlang.Rustup
```

Then open a new Git Bash window, which comes with Git, and run the commands of
this book there. They are written for a Unix shell, and so are the scripts,
`scripts/ci.sh` among them.

Run `python3 --version` there once. The scripts and the browser build call Python
by that name, which other Python installers may not provide, and the Python
install manager downloads the latest Python on the first call. If Windows answers
with a hint about the Microsoft Store, open **Manage app execution aliases** from
the Start menu and turn the **Python (default)** entries off and on again.

## Sibling repositories

The workspace takes crates from sibling repositories (Navigate, Indicate,
Aviate, and so on) as git dependencies, each pinned to a full commit `rev` in
`Cargo.toml`. Cargo fetches them on the first build, so a plain clone builds
with nothing checked out beside it. `scripts/check-sibling-sources.sh` keeps
every entry for one repository on one `rev` and requires `Cargo.lock` to build
each repository from that one revision; to move a sibling, change its `rev` on
every line that names the repository and run any `cargo` command.

To build against local checkouts while changing a sibling, run

```sh
scripts/use-local-siblings.sh Navigate Indicate=~/Indicate-analog   # or --all
```

It writes a git-ignored Cargo config in this checkout (.cargo/config.toml, so
each worktree chooses for itself) that patches every crate taken from those
repositories to the directory given as `<Repo>=<dir>` (any checkout or
worktree of that repository), else to `../<Repo>`, or to `$SIBLINGS_DIR/<Repo>`
when `SIBLINGS_DIR` is set. It refuses a directory that does not track those
crates and prints where each repository now builds from. The patch rewrites
`Cargo.lock`, so `scripts/check-sibling-sources.sh` and every `--locked` CI
build fail until `scripts/use-local-siblings.sh --none` removes the override
and restores the pinned sources. To land a cross-repository change, merge the
sibling first, move the `rev` to that commit, then run `--none`.

The toolchain comes from `rust-toolchain.toml`. `rustup` installs it on the
first `cargo` command.

## Run the desktop cockpit

```sh
cargo run -p simulate --release
```

This program has avionics from three sister projects. Pick their aircraft in the
hangar of the Flight Hub, where the list names the avionics:

| Aircraft | Avionics |
|---|---|
| Light single with two displays, a Cessna 172 | [Sim1000](https://github.com/SokolySystems/Sim1000) |
| Cessna 172 in the livery N642SP | [Sim3X](https://github.com/luofang34/Sim3X) |
| Citation Longitude | [Sim5000](https://github.com/luofang34/Sim5000) |

At each start it writes the first of these aircraft into `simulate/aircraft` in your
cache folder: `%LOCALAPPDATA%` on Windows, otherwise `$XDG_CACHE_HOME` or `~/.cache`.
`cargo run -p simulate-app --release` runs the simulator without the avionics, as the
browser build does.

The window opens in free flight in the default aircraft. [Flying the
Simulator](flying.md) covers the controls. Logging goes through `tracing`, and
`RUST_LOG` overrides the default filter.

### Without Vulkan on Windows

Where the graphics driver offers no Vulkan, Simulate draws with DirectX 12. The
shader compiler that Windows has built in can't compile the clouds, so the sky
stays without them until Microsoft's newer one is beside the program:

```sh
python3 scripts/fetch-dxc.py target/release
```

`scripts/build-game.sh --native` builds the program and does the same. To give
the program to somebody else, hand on `dxcompiler.dll` and the folder
`dxcompiler-notices` with it.

## Run in the browser

```sh
rustup target add wasm32-unknown-unknown
cargo install trunk
cd apps/simulate-app
trunk serve --release
```

Open the address trunk prints. The browser build uses WebGPU and falls back to
WebGL2. Gamepads work through the browser Gamepad API.

## Scenery and environment variables

By default the maps stream real-world tiles: Esri World Imagery, AWS Terrain
Tiles (Terrarium elevation), and OpenFreeMap vectors.

| Variable | Platform | Effect |
|---|---|---|
| `SIMULATE_OFFLINE_SCENERY` | native | When set to any value, uses the built-in synthetic regional catalog instead of tile servers. No network is used. |
| `SIMULATE_TILE_CACHE_DIR` | native | Directory where downloaded tiles are kept across runs. Without it, tiles go to `target/simulate-tile-cache` in the workspace. |
| `SIMULATE_TILE_CACHE` | native | Persistent tile cache directory used by `link-replay` for Mapzen Terrarium DEM and satellite orthoimagery tiles (defaults to `~/.cache/simulate/tiles`). |
| `SIMULATE_AIRPORT_PACK` | native | Path to a `SIMAPT01` airport pack that replaces the embedded airport database. If the file fails to load, the embedded database is used. |

The Flight Hub's flight tab also switches scenery mode while the app is running.

## Run headless

`ironbird` needs no GPU or window. This closes Aviate's fixed-wing controller
around the built-in C172 for 30 simulated seconds and logs a summary:

```sh
cargo run --release -p ironbird -- --mode tier0-c172 --duration-s 30
```

`link-replay` flies `#v=2` simulation links, JSON scenario specs, and built-in
navigation/spoofing presets natively without a browser, caching DEM and imagery
tiles under `SIMULATE_TILE_CACHE` and recording NDJSON trajectories plus run
summaries (`--out <trace-path>` and `--summary <report-path>`):

```sh
cargo run --release -p link-replay -- --preset zaragoza --duration-s 60 --sample-hz 10
```

[Flying an External Autopilot](external-autopilots.md) builds on this. The
[CLI reference](cli-and-schema-reference.md) lists every mode.
