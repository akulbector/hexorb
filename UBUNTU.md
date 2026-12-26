# Hexorb on Ubuntu

These steps are for Ubuntu 22.04 or 24.04 on a normal desktop (X11 or Wayland). The game builds and passes its tests on x86-64 Linux (Fedora 42), but has not been played on a Linux desktop yet; see "Not tested" at the end.

## 1. Install Rust and the system packages

```sh
sudo apt update
sudo apt install build-essential pkg-config curl \
    libasound2-dev \
    libvulkan1 mesa-vulkan-drivers \
    libx11-6 libxcursor1 libxrandr2 libxi6 libxkbcommon0 libxkbcommon-x11-0 libwayland-client0
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
source "$HOME/.cargo/env"
rustc --version    # must be 1.85 or newer (the code uses Rust 2024)
```

- `libasound2-dev` is the only package the build itself needs (the sound library links to ALSA). The others are loaded when the game starts; a desktop install usually has them already.
- On NVIDIA cards with the proprietary driver, the driver package provides Vulkan; `mesa-vulkan-drivers` is for Intel and AMD.

## 2. Get the code

```sh
git clone https://github.com/akulbector/hexorb.git
```

## 3. Build and run

```sh
cd hexorb
cargo build --release
cargo run --release                     # start screen: single player, host or join
```

The first build downloads the crates and takes a few minutes. The save file `planet_save.bin` is written in the folder you start the game from.

## 4. Play together

On the machine that hosts:

```sh
cargo run --release -- --host --name Alice
```

The top right of the screen shows `Hosting at 192.168.x.y:47800`. On the other machine either pick **Join LAN game** on the start screen and choose the game from the list, or type the address there, or run:

```sh
cargo run --release -- --join 192.168.x.y --name Bob
```

Add `--port N` to the host command to use another TCP port, and `:N` to the join address to match. `--pvp` on the host lets players hurt each other (off by default).

## 5. Firewall

The game uses TCP port 47800 for play and UDP port 47801 for finding games on the LAN.

- **Ubuntu:** `ufw` is off by default on desktop installs (`sudo ufw status` shows `inactive`). If it is active, open the ports on both machines:
  ```sh
  sudo ufw allow 47800/tcp
  sudo ufw allow 47801/udp
  ```
  Remove the rules later with `sudo ufw delete allow 47800/tcp` and `sudo ufw delete allow 47801/udp`.
- **macOS:** the first time you host or open the join screen, macOS asks whether `hexorb` may accept incoming network connections. Click **Allow**. If you clicked Deny, change it in System Settings → Network → Firewall → Options.
- If the join list stays empty but typing the address works, UDP broadcast or multicast is blocked (common on guest Wi-Fi and some routers). Typing the address is enough to play.

## 6. Troubleshooting

| Problem | What to try |
|---|---|
| `failed to run custom build command for alsa-sys` | `sudo apt install libasound2-dev pkg-config` |
| `no GPU adapter`, or a crash at start | Check Vulkan with `sudo apt install vulkan-tools && vulkaninfo --summary`. To force OpenGL instead: `WGPU_BACKEND=gl cargo run --release` |
| Mouse does not turn the camera on Wayland | Click in the window to capture the mouse. If it still fails, run under X11: `WAYLAND_DISPLAY= cargo run --release` |
| No sound | The game keeps running without sound if no audio device opens; the console prints why. With PipeWire, check that `pipewire-alsa` is installed. |
| "Version mismatch" when joining | Both machines must run the same build. Copy the same source to both and rebuild. |
| "different planet grid" when joining | The two machines built different planet grids. Report it: this is a bug. |
| "connection refused" or "timed out" when joining | Check the address, that the host is still running, and the firewall rules above. |
| "the port is already in use" when hosting | Another copy of the game is hosting. Close it, or host with `--port 47810`. |

## Not tested

The game was built and its 28 tests were run on x86-64 Fedora 42, on a server with no screen. It has not been built on Ubuntu, and it has not been played in a window on any Linux desktop. The platform code was reviewed:

- Graphics: Vulkan first, then OpenGL, or whatever `WGPU_BACKEND` says.
- Window and mouse: winit with both X11 and Wayland enabled; the mouse is locked, or confined if locking fails, and the camera uses raw mouse motion.
- Sound: cpal through ALSA, which PipeWire and PulseAudio also serve. The game accepts 16-bit, 32-bit and float output, and runs silently if no device opens.
- The network messages and save files are little-endian with fixed sizes, so they do not depend on the CPU or the operating system. When a guest joins, it compares a hash of every chunk of the generated world with the host's. If any differ, the guest downloads those chunks from the host and the HUD says how many differed.
