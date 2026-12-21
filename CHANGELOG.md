# Changelog

## Unreleased

### Added

- Add CONTRIBUTING.md (2026-12-02, `4184300`)
- Implement real xtask runner: deps, topo order, execution (2026-12-02, `7653591`)
- Add SECURITY.md (2026-12-02, `cf7faa4`)
- Add docs directory (2026-12-02, `2e1487e`)
- Add CHANGELOG.md (2026-12-02, `f063d9e`)
- initial xtask implementation (2026-11-30, `23da7b1`)
- Add unit tests for cpio writer and QEMU args (2026-11-29, `88494d8`)
- Implement xtask (2026-11-25, `3f8c459`)

### Fixed

- add shebang and exec bit to tools-sigmaos.sh (2026-11-29, `e131f6c`)
- Fix clippy warnings in xtask cpio padding and dispatch borrows (2026-11-25, `5bf9aac`)
- Fix cpio newc writer: ASCII hex fields + ino=0 trailer (2026-11-25, `b59d1a7`)

### Changed

- Update AGENTS.md with standard format (2026-11-29, `670cf23`)
- Update COMPONENT.toml with detailed metadata (2026-11-29, `4078766`)
- expose user binaries under /bin/ (FHS parity) (2026-11-27, `d42f986`)
- Pack etc/hostname and etc/os-release into initramfs (2026-11-27, `de89c50`)
- Pack the /sh rescue shell into the initramfs (2026-11-26, `8733592`)
- add -cpu max for x2APIC/LAPIC timer support (2026-11-25, `f8ff0fd`)
- build-userspace: sigma-init for x86_64-unknown-none; /init = sigma-init (2026-11-25, `798bc46`)
