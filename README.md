# Averion Launcher

<img src="assets/logo/logo.png" alt="Averion Launcher logo" width="128">

Averion is a native desktop launcher for Minecraft Java Edition on x86_64 Linux and Windows. It builds as a single Rust executable with Iced and the wgpu renderer. Every installation and launch uses Fabric Loader.

## Install and play

On first launch, Averion selects the newest stable Minecraft release in its built-in catalog. Later launches restore the last selected release. If that release is unavailable in the catalog, Averion uses the newest listed release until you choose a version.

1. Open **Versions**, choose a version family, then select a Minecraft release. The built-in catalog lists 35 releases from 1.16.5 through 26.3. Installation requires compatible builds of Fabric Loader, Fabric API and Averion Client for the exact release.
2. Select **Download** on **Home**. Averion downloads and verifies the game files, extracts native libraries and uses Mojang metadata to select the required Java version. It reuses a compatible 64-bit system Java installation or downloads Mojang's runtime. **Home** shows progress and offers **Cancel** during installation or **Retry** after a failure.
3. Open **Profile** from the top-right profile button. Enter a username with 3–16 ASCII letters, digits or underscores and choose **Save offline profile**. Select **Use account** to switch to another saved profile. Offline profiles support local play.
4. Return to **Home** and select **Play**. Averion checks the installation and starts Minecraft in a separate process. Use **Repair** when the launcher reports missing or damaged files. The launch status gives the output folder containing `stdout.log` and `stderr.log`.

Installation, repair and managed mod updates use internet access to resolve and download files. If installation reports a missing Averion Client build, choose a release with a published `averion-client-<version>.jar` and a SHA-256 digest. An installed version can start using local files with an offline profile. [Installation and verification details](docs/ARCHITECTURE.md#fabric-installation)

**Settings** includes a **Start maximized** toggle (saved for later launches) and a **Reduced motion** control for the current launcher session. On **Home**, click **Startup details** or press **F1** to see the launcher version and renderer. [Interface and keyboard controls](docs/UI-DESIGN.md)

## Manage mods

Every installation includes Fabric Loader, Fabric API and Averion Client. Averion also installs compatible releases of the optional curated mods Sodium, Lithium and FerriteCore when available.

On **Mods**, select **Update Fabric and managed mods** to resolve the latest compatible stack for the selected installed version. **Browse Modrinth** and **Open mods folder** help you add or remove your own Fabric JARs. Manual mods have a separate folder for each Minecraft release. Installing from Modrinth resolves required dependencies, offers optional ones and refuses versions that conflict with the profile; resource packs and shaders install into the selected profile. Importing a `.mrpack` downloads and verifies every listed file and applies its overrides into an isolated modpack profile. Worlds and game settings are shared across releases in the Averion game directory.

## Microsoft sign-in

**Sign in with Microsoft** is available in **Profile** alongside offline profiles. Without `AVERION_MICROSOFT_CLIENT_ID`, Averion uses the `login.live.com` desktop OAuth flow (`oauth20_desktop.srf` redirect URL/code entry). When `AVERION_MICROSOFT_CLIENT_ID` is configured, Averion additionally enables automatic localhost PKCE sign-in and **Sign in with code** (device code flow).

The authentication implementation uses browser sign-in and checks Minecraft Java ownership and the player's profile. It stores Microsoft refresh credentials in Secret Service on Linux or Credential Manager on Windows.

Developer builds with sign-in enabled require a Microsoft Entra registration that supports personal accounts, lists `http://localhost` under **Mobile and desktop applications**, and has Minecraft Java Game Service API approval. Supply the public **Application (client) ID** as a hyphenated UUID through `AVERION_MICROSOFT_CLIENT_ID` at build time or before starting Averion. A runtime value takes precedence over the build-time default. On Linux, the flow also requires `xdg-open` and an available, unlocked Secret Service provider. [Registration and authentication details](docs/ARCHITECTURE.md#microsoft-sign-in-registration-prerequisites)

## Discord Rich Presence

While Averion is open, Discord can show **Playing Averion Launcher**, switching to the Minecraft version, Fabric Loader and Averion Client while a game is running and back to the launcher afterwards. The toggle lives in **Settings** and applies to the current session only.

Presence uses Discord's local socket only — no account linking, no backend service, no background process — and quietly does nothing when Discord is not running. Create an application in the Discord Developer Portal, name it **Averion Launcher** so the status reads “Playing Averion Launcher”, and supply its public **Application ID** through `AVERION_DISCORD_CLIENT_ID` at build time or before starting Averion. A runtime value takes precedence over the build-time default.

## Game files and logs

Averion stores its data under `~/.averion/` on Linux and `%APPDATA%\.averion\` on Windows.

| Path relative to the game directory | Contents |
| --- | --- |
| `saves/` | Local worlds |
| `versions/<version>/` | Per-version game files and managed Fabric stack |
| `profiles/<version>/mods/` | Manually installed mods for that version |
| `modpacks/<name>/` | Isolated profile for each custom or imported modpack |
| `cache/mrpacks/` | Downloaded Modrinth modpack archives |
| `config/selected-version` | Last selected Minecraft release |
| `java/` | Java runtimes downloaded by Averion |
| `logs/minecraft-*/` | Captured output for each Minecraft launch |
| `launcher-logs/launcher.log` | Launcher startup errors and panics (release builds have no console) |

## Build and run from source

Install Rust through rustup. The repository requests stable Rust with rustfmt and Clippy.

- **Linux** requires an X11 or Wayland desktop session. Install a C compiler and linker, pkg-config, OpenSSL development libraries, CA certificates, X11/XCB, Wayland and xkbcommon development libraries, and system fonts. The CI workflow lists the packages for Ubuntu 24.04. [Linux build dependencies](.github/workflows/ci.yml)
- **Windows** uses the x86_64 MSVC Rust toolchain, Visual Studio C++ Build Tools and a Windows SDK.

The launcher reads all URLs, hosts and feature IDs from a `.env` file; it does not ship built-in fallbacks. The build embeds that configuration into the executable — `build.rs` stages `.env` (or `.env.example` when a fresh clone has none) and `src/config/env.rs` parses the embedded copy — so the launcher starts from any directory with no file beside it. On a fresh clone, stage the template first:

```sh
cp .env.example .env
```

Fill in every value before the first start and rebuild after each change — a missing key stops the launcher with an explanatory error. Release builds have no console, so startup failures and panics are appended to `launcher-logs/launcher.log` in the data directory instead.

From the repository root, start the launcher with:

```sh
cargo run --locked
```

The `dev` profile optimizes dependencies at level 2 so the CPU renderer stays
responsive in debug builds; the first build after a dependency change is
longer, later builds are not. Debug executables keep a console so panics stay
visible during development.

Build an optimized executable with:

```sh
cargo build --release --locked
```

The executable is `target/release/averion-launcher` on Linux and `target/release/averion-launcher.exe` on Windows.

## Development and status

GitHub Actions runs formatting, tests, compilation checks, Clippy and release builds on Linux and Windows. Run the development checks locally with:

```sh
cargo fmt --check
cargo test --locked
cargo check --locked
cargo clippy --locked --all-targets -- -D warnings
```

The launcher targets machines with **2 GB of total physical RAM**. Minecraft has separate requirements. Usability on 2 GB systems and interactive Windows runtime testing remain pending. [Performance measurements and validation plan](docs/PERFORMANCE.md)

- [Architecture](docs/ARCHITECTURE.md)
- [Source tree](docs/PROJECT-STRUCTURE.md)
- [UI design decisions](docs/DESIGN-DECISIONS.md)
- [Development rules](AGENTS.md)

## License

Averion's source code is released under the [MIT License](LICENSE).

The license does not cover third-party material. The update covers in `assets/version-covers/` are Mojang Studios artwork (credits in [that folder's README](assets/version-covers/README.md)) and remain the property of their owners. Minecraft is a trademark of Mojang Studios; Averion is not affiliated with Mojang or Microsoft.
