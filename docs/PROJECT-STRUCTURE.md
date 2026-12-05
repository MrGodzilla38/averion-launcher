# Source tree

```text
.github/workflows/ci.yml    Linux and Windows Cargo validation
.gitignore                 Local Cargo build output
AGENTS.md                  Project engineering and phase rules
Cargo.toml                 Binary package, version and Iced features
Cargo.lock                 Reproducible dependency resolution
rust-toolchain.toml        Stable Rust and development components
README.md                  Setup, scope and project status
docs/
  ARCHITECTURE.md          Event path, renderer and future core boundaries
  PERFORMANCE.md           Measurement protocol and validation record
  PROJECT-STRUCTURE.md     Source map
  APP-ARCHITECTURE.md      Implemented shell and guidance for later features
  DECISIONS-REQUIRED.md    Shell choices and outstanding product decisions
  PHASE-02-PLAN.md         Accepted stages, outcomes and verification record
  PROPOSED-PROJECT-STRUCTURE.md  Phase 02 tree and deferred module proposals
  UI-DESIGN.md             Native widget and interaction guidance
src/
  main.rs                  Desktop entry point
  lib.rs                   Window setup and download workflow entry points
  app.rs                   Iced update and view delegation, message-path test
  app/installation.rs      Active download plan, cancellation, retry and progress updates
  app/state.rs             Route, selection, focus order, preferences and disclosure tests
  account.rs               Offline profile validation, UUIDs and persistence
  api/                     Centralized external API clients and endpoint builders
    mod.rs                 API module exports
    cache.rs               Tagged API metadata and image cache with replacement cleanup
    client.rs              Shared HTTPS transport, trusted URL validation and request limits
    microsoft.rs           Microsoft OAuth/Device Code, Xbox Live, XSTS and Minecraft Services API
    mojang.rs              Mojang manifest, runtime catalog, asset and skin API endpoints
    fabric.rs              Fabric Meta and Maven API endpoints
    modrinth.rs            Modrinth API and CDN endpoints
    github.rs              GitHub releases API and release asset checks
  app/game.rs              Local account and installation discovery, launch status
  launch.rs                Process ownership, output capture and exit reporting
  launch/arguments.rs       JVM and game argument resolution
  catalog.rs               Local sample IDs and deterministic scene lookup
  download.rs              Sequential transfers, byte progress and safe publication
  download/batch.rs        Bounded parallel verification and aggregate progress
  download/integrity.rs    Trusted digest verification
  download/tests.rs        Deterministic transport and real filesystem tests
  game_directory.rs        Managed Linux and Windows data layout
  mojang.rs                Mojang manifest, release validation and download planning
  mojang/arguments.rs      Mojang launch argument metadata and feature/OS rules
  mojang/record.rs         Verified per-version installation records
  mojang/fabric.rs         Fabric installation records and verified artifact pipeline
  mojang/fabric/loader.rs  Loader resolution, profiles, and Maven artifacts
  mojang/fabric/mods.rs    Averion Client and Modrinth release selection
  mojang/fabric/mods/metadata.rs  Fabric JAR metadata and dependency predicates
  mojang/assets.rs         Bounded parsing and hash-based asset object plans
  mojang/cache.rs          Bounded, staged metadata cache
  mojang/java.rs           Runtime requirements, Mojang catalog and managed reuse
  mojang/java/detect.rs    System Java discovery and bounded compatibility probe
  mojang/java/package.rs   Runtime manifest validation and verified provisioning
  mojang/java/tests.rs     Catalog, compatibility and opt-in provisioning tests
  mojang/java/package/tests.rs  Package, path and decoder safety fixtures
  mojang/libraries.rs      Platform rules, library JARs and native classifiers
  mojang/libraries/tests.rs  Rule and artifact fixtures
  mojang/natives.rs        Verified ZIP extraction with no-clobber publication
  mojang/natives/tests.rs  Archive safety and reuse fixtures
  mojang/tests.rs          Metadata fixtures and opt-in live HTTPS verification
  desktop_entry.rs         Linux-only per-user .desktop entry and icons so Wayland shows the Averion icon
  message.rs               Application message enum
  theme.rs                 Central dark palette
  ui/
    mod.rs                 Shared shell, navigation and controls
    input.rs               Iced keyboard event translation and tests
    home.rs                Selected scene, Versions entry card, download and launch status and F1 disclosure
    pages.rs               Six secondary destinations and announcement rows
    art.rs                 Stable handles for offline artwork and icons
assets/terrain/            Original generated RGBA foreground/background plates and authoring script
assets/icons/              Original icon strip and its vector source
assets/logo/               Owner-supplied Averion logo source and its bundled 256 × 256 RGBA plane
assets/logo/averion.ico    Multi-size Windows executable icon, embedded by build.rs (derived from logo.png)
assets/linux/              Linux desktop entry and hicolor-sized PNG icons for packaging
build.rs                   Embeds the Windows executable icon with winresource (Windows targets only)
```

The download manager and Mojang resolver are independent of the UI. The application bridges install and launch events into Iced messages. Future domain and infrastructure modules are listed in the [growth map](PROPOSED-PROJECT-STRUCTURE.md#growth-map-once-a-feature-has-a-caller).
