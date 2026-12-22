# SigmaOS-xtask Component Wiki

Build runner and QEMU orchestrator for SigmaOS kernel and userspace

## Overview

SigmaOS-xtask is a SigmaOS component. **Kind:** tool · **Category:** sigmaos

**Provides:** `build_orchestrator`, `qemu_runner`

**Depends on:** `sigmaos-sigma-kernel` `sigmaos-sigma-bootloader` `sigmaos-initramfs`

**License:** GPL-3.0-or-later · **Maturity:** Stable

**Test evidence:** 7 unit tests for cpio writer and QEMU args

## Engineering principles

SigmaOS components follow fleet-wide rules: single responsibility,
fail-fast errors, secure defaults, SOLID/GRASP, DRY/KISS/YAGNI,
AAA + FIRST testing, SigmaOS identity only, GPL-3.0-or-later, and
`#![forbid(unsafe_code)]` outside kernel/driver modules.

## Development & verification

Run the build/test/lint gates before committing:

```sh
cargo build
cargo test
cargo clippy -- -D warnings
cargo fmt --check
```

See `AGENTS.md` and `COMPONENT.toml` for the full contract and agent rules.

## Roadmap

**Next milestone:** Integration with CI/CD pipeline

## See Also

- [Home](Home.md)
- [SigmaOS connector](https://github.com/AaryanSinghChauhan09/SigmaOS) — fleet registry and hub

---

*This page summarizes registry metadata; implementation details are established from the component repository's source, CI, and release evidence.*
