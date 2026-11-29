//! xtask — SigmaOS build runner and QEMU orchestrator.
//!
//! Commands:
//!   xtask build-kernel     build sigma-kernel for x86_64-unknown-none
//!   xtask build-userspace  build sigma-sh (and future user binaries)
//!   xtask initramfs        pack user binaries into a cpio archive
//!   xtask kernel-elf       produce kernel.elf + bootloader header
//!   xtask qemu             boot the kernel in QEMU (serial + vga)
//!   xtask qemu-debug       same, with GDB stub on :1234
//!   xtask test-qemu        run the kernel test suite under QEMU
//!   xtask status           report toolchain/binary presence

use clap::{Parser, Subcommand};
use std::path::{Path, PathBuf};
use std::process::Command as Proc;

#[derive(Parser)]
#[command(name = "xtask", about = "SigmaOS build & QEMU orchestrator")]
struct Cli {
    /// Repo root (defaults to parent of this crate, or $SIGMAOS_SRC)
    #[arg(long, global = true)]
    root: Option<PathBuf>,

    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
    /// Build the kernel for x86_64-unknown-none.
    BuildKernel,
    /// Build userspace binaries (sigma-sh).
    BuildUserspace,
    /// Pack initramfs cpio from user binaries.
    Initramfs {
        /// Output archive path.
        #[arg(long, default_value = "target/initramfs.cpio")]
        out: PathBuf,
    },
    /// Produce kernel ELF with Multiboot2 header embedded.
    KernelElf {
        /// Output path.
        #[arg(long, default_value = "target/kernel.elf")]
        out: PathBuf,
    },
    /// Boot kernel in QEMU (serial console + VGA).
    Qemu {
        /// Kernel ELF path.
        #[arg(long, default_value = "target/kernel.elf")]
        kernel: PathBuf,
        /// Initramfs path.
        #[arg(long, default_value = "target/initramfs.cpio")]
        initramfs: PathBuf,
        /// RAM in MiB.
        #[arg(long, default_value_t = 512)]
        mem: u32,
        /// Timeout seconds (0 = run forever).
        #[arg(long, default_value_t = 0)]
        timeout: u32,
    },
    /// Boot with GDB stub on localhost:1234.
    QemuDebug {
        #[arg(long, default_value = "target/kernel.elf")]
        kernel: PathBuf,
    },
    /// Run kernel tests under QEMU via isa-debug-exit.
    TestQemu,
    /// Report which toolchain pieces are present.
    Status,
}

fn root(cli_root: &Option<PathBuf>) -> PathBuf {
    if let Some(r) = cli_root {
        return r.clone();
    }
    if let Ok(src) = std::env::var("SIGMAOS_SRC") {
        return PathBuf::from(src);
    }
    // xtask lives in <root>/SigmaOS-xtask or is invoked from root
    let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    if cwd.join("SigmaOS-sigma-kernel").is_dir() {
        cwd
    } else {
        cwd.join("..")
            .canonicalize()
            .unwrap_or_else(|_| cwd.clone())
    }
}

fn repo(root: &Path, name: &str) -> PathBuf {
    root.join(format!("SigmaOS-{}", name))
}

fn run(cmd: &mut Proc, what: &str) -> Result<(), String> {
    let status = cmd
        .status()
        .map_err(|e| format!("failed to spawn {}: {}", what, e))?;
    if !status.success() {
        return Err(format!("{} exited with {}", what, status));
    }
    Ok(())
}

fn cargo_build(dir: &Path, target: Option<&str>) -> Result<(), String> {
    let mut c = Proc::new("cargo");
    c.arg("build").arg("--release").current_dir(dir);
    if let Some(t) = target {
        c.arg("--target").arg(t);
    }
    run(&mut c, "cargo build")
}

fn cmd_build_kernel(root: &Path) -> Result<(), String> {
    println!("== building sigma-kernel (x86_64-unknown-none) ==");
    cargo_build(&repo(root, "sigma-kernel"), Some("x86_64-unknown-none"))
}

fn cmd_build_userspace(root: &Path) -> Result<(), String> {
    println!("== building sigma-sh ==");
    let sh = repo(root, "sigma-sh");
    let mut c0 = Proc::new("cargo");
    c0.arg("build")
        .arg("--release")
        .arg("--bin")
        .arg("sigma-sh")
        .current_dir(&sh);
    run(&mut c0, "cargo build sigma-sh")?;
    println!("== building sigma-init (x86_64-unknown-none) ==");
    let sh = repo(root, "sigma-sh");
    let mut c = Proc::new("cargo");
    c.arg("build")
        .arg("--release")
        .arg("--features")
        .arg("sigmaos-target")
        .arg("--bin")
        .arg("sigma-init")
        .arg("--bin")
        .arg("sigma-child")
        .arg("--bin")
        .arg("sh")
        .arg("--target")
        .arg("x86_64-unknown-none")
        .current_dir(&sh);
    run(&mut c, "cargo build sigma-init")
}

fn cmd_initramfs(root: &Path, out: &Path) -> Result<(), String> {
    println!("== packing initramfs -> {} ==", out.display());
    if let Some(p) = out.parent() {
        std::fs::create_dir_all(p).map_err(|e| e.to_string())?;
    }
    let mut entries: Vec<(String, PathBuf)> = Vec::new();
    // stage known userspace binaries
    for (name, rel) in [
        (
            "init",
            "sigma-sh/target/x86_64-unknown-none/release/sigma-init",
        ),
        (
            "child",
            "sigma-sh/target/x86_64-unknown-none/release/sigma-child",
        ),
        ("sh", "sigma-sh/target/x86_64-unknown-none/release/sh"),
    ] {
        let p = repo(root, rel.split('/').next().unwrap())
            .join(rel.split_once('/').map(|(_, r)| r).unwrap_or(rel));
        if p.exists() {
            entries.push((name.to_string(), p));
        }
    }
    if entries.is_empty() {
        return Err("no userspace binaries found — run `xtask build-userspace` first".into());
    }
    // cpio newc writer
    let mut buf = Vec::new();
    let mut n_members = 0usize;
    for (arcname, src) in &entries {
        let data = std::fs::read(src).map_err(|e| format!("read {}: {}", src.display(), e))?;
        push_newc(&mut buf, arcname, &data, 0o755);
        n_members += 1;
        // FHS parity: also expose each binary under /bin/ so PATH
        // lookups (/bin first) and `which` work. Root entries stay —
        // sigma-init hardcodes /init, /child, /sh.
        if arcname != "init" {
            let bin_name = format!("bin/{}", arcname);
            push_newc(&mut buf, &bin_name, &data, 0o755);
            n_members += 1;
        }
    }
    // Distro-parity metadata files (parents auto-created by the VFS).
    push_newc(&mut buf, "etc/hostname", b"sigmaos\n", 0o644);
    n_members += 1;
    push_newc(
        &mut buf,
        "etc/os-release",
        b"NAME=\"SigmaOS\"\nID=sigmaos\nID_LIKE=arch\nPRETTY_NAME=\"SigmaOS\"\nVERSION_ID=0.1\n",
        0o644,
    );
    n_members += 1;
    push_newc_trailer(&mut buf);
    std::fs::write(out, &buf).map_err(|e| e.to_string())?;
    println!("   {} archive members, {} bytes", n_members, buf.len());
    Ok(())
}

fn hex8_usize(v: usize) -> [u8; 8] {
    // cpio newc fields are 8 ASCII hex digits, not binary.
    let s = format!("{:08x}", v);
    let mut b = [0u8; 8];
    b.copy_from_slice(s.as_bytes());
    b
}

fn push_newc(buf: &mut Vec<u8>, name: &str, data: &[u8], mode: u32) {
    push_newc_ino(buf, name, data, mode, 1);
}

fn push_newc_ino(buf: &mut Vec<u8>, name: &str, data: &[u8], mode: u32, ino: usize) {
    // newc header: magic(6) ino(8) mode(8) uid(8) gid(8) nlink(8)
    // mtime(8) filesize(8) devmaj(8) devmin(8) rdevmaj(8) rdevmin(8)
    // namesize(8) check(8) = 110 bytes, then name NUL, pad to 4
    let namesize = name.len() + 1;
    let mut hdr = Vec::with_capacity(110);
    hdr.extend_from_slice(b"070701");
    let fields: [usize; 13] = [
        ino,
        mode as usize,
        0,
        0,
        1,          // uid gid nlink
        0,          // mtime
        data.len(), // filesize
        0,
        0,
        0,
        0,        // dev/rdev
        namesize, // namesize
        0,        // check
    ];
    for f in fields {
        hdr.extend_from_slice(&hex8_usize(f));
    }
    assert_eq!(hdr.len(), 110);
    buf.extend_from_slice(&hdr);
    buf.extend_from_slice(name.as_bytes());
    buf.push(0);
    while !buf.len().is_multiple_of(4) {
        buf.push(0);
    }
    buf.extend_from_slice(data);
    while !buf.len().is_multiple_of(4) {
        buf.push(0);
    }
}

fn push_newc_trailer(buf: &mut Vec<u8>) {
    push_newc_ino(buf, "TRAILER!!!", &[], 0, 0);
    // pad archive to 512
    while !buf.len().is_multiple_of(512) {
        buf.push(0);
    }
}

fn cmd_kernel_elf(root: &Path, out: &Path) -> Result<(), String> {
    println!("== building sigma-kernel ELF (x86_64-unknown-none) ==");
    let kdir = repo(root, "sigma-kernel");
    let mut c = Proc::new("cargo");
    c.arg("build")
        .arg("--release")
        .arg("--target")
        .arg("x86_64-unknown-none")
        .arg("--bin")
        .arg("sigma-kernel")
        .current_dir(&kdir);
    run(&mut c, "cargo build kernel")?;

    let elf = kdir.join("target/x86_64-unknown-none/release/sigma-kernel");
    if !elf.exists() {
        return Err(format!("kernel ELF not found at {}", elf.display()));
    }
    if let Some(p) = out.parent() {
        std::fs::create_dir_all(p).map_err(|e| e.to_string())?;
    }
    std::fs::copy(&elf, out).map_err(|e| format!("copy ELF: {}", e))?;
    println!("   kernel ELF -> {}", out.display());
    Ok(())
}

fn qemu_args(kernel: &Path, initramfs: &Path, mem: u32) -> Vec<String> {
    vec![
        "-machine".into(),
        "q35".into(),
        "-cpu".into(),
        "max".into(),
        "-m".into(),
        format!("{}M", mem),
        "-kernel".into(),
        kernel.display().to_string(),
        "-initrd".into(),
        initramfs.display().to_string(),
        "-serial".into(),
        "stdio".into(),
        "-display".into(),
        "none".into(),
        "-no-reboot".into(),
    ]
}

fn check_qemu() -> Result<(), String> {
    let ok = Proc::new("qemu-system-x86_64")
        .arg("--version")
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false);
    if !ok {
        return Err("qemu-system-x86_64 not found on PATH".into());
    }
    Ok(())
}

fn cmd_qemu(kernel: &Path, initramfs: &Path, mem: u32, timeout: u32) -> Result<(), String> {
    check_qemu()?;
    if !kernel.exists() {
        return Err(format!(
            "kernel not found: {} — run `xtask kernel-elf`",
            kernel.display()
        ));
    }
    if !initramfs.exists() {
        return Err(format!(
            "initramfs not found: {} — run `xtask initramfs`",
            initramfs.display()
        ));
    }
    let mut args = qemu_args(kernel, initramfs, mem);
    if timeout > 0 {
        args.push("-device".into());
        args.push("isa-debug-exit,iobase=0xf4,iosize=0x04".into());
    }
    println!("qemu-system-x86_64 {}", args.join(" "));
    let mut c = Proc::new("qemu-system-x86_64");
    c.args(&args);
    if timeout > 0 {
        // wrap in `timeout` so the VM exits cleanly
        let mut t = Proc::new("timeout");
        t.arg(format!("{}s", timeout))
            .arg("qemu-system-x86_64")
            .args(&args);
        run(&mut t, "qemu")
    } else {
        let st = c.status().map_err(|e| format!("qemu spawn: {}", e))?;
        if !st.success() {
            return Err(format!("qemu exited {}", st));
        }
        Ok(())
    }
}

fn cmd_status(root: &Path) {
    let checks: Vec<(&str, Proc)> = vec![
        ("cargo", {
            let mut c = Proc::new("cargo");
            c.arg("--version");
            c
        }),
        ("rustc x86_64-unknown-none target", {
            let mut c = Proc::new("rustc");
            c.arg("--print").arg("target-list");
            c
        }),
        ("qemu-system-x86_64", {
            let mut c = Proc::new("qemu-system-x86_64");
            c.arg("--version");
            c
        }),
        ("gdb", {
            let mut c = Proc::new("gdb");
            c.arg("--version");
            c
        }),
        ("ovmf dirs", {
            let mut c = Proc::new("sh");
            c.arg("-c")
                .arg("ls /usr/share/OVMF /usr/share/edk2 /usr/share/qemu 2>/dev/null | head -1");
            c
        }),
    ];
    for (name, mut c) in checks {
        let ok = c.output().map(|o| o.status.success()).unwrap_or(false);
        println!("{:<38} {}", name, if ok { "ok" } else { "MISSING" });
    }
    for (name, dir) in [
        ("sigma-kernel", repo(root, "sigma-kernel")),
        ("sigma-sh", repo(root, "sigma-sh")),
        ("sigma-sys", repo(root, "sigma-sys")),
        ("sigma-bootloader", repo(root, "sigma-bootloader")),
        ("initramfs", repo(root, "initramfs")),
    ] {
        println!(
            "{:<38} {}",
            format!("repo SigmaOS-{}", name),
            if dir.is_dir() { "present" } else { "MISSING" }
        );
    }
}

fn main() {
    env_logger::init();
    let cli = Cli::parse();
    let r = root(&cli.root);
    println!("root: {}", r.display());
    if let Err(e) = dispatch(cli, &r) {
        eprintln!("xtask: {}", e);
        std::process::exit(1);
    }
}

fn dispatch(cli: Cli, r: &Path) -> Result<(), String> {
    match cli.cmd {
        Cmd::BuildKernel => cmd_build_kernel(r),
        Cmd::BuildUserspace => cmd_build_userspace(r),
        Cmd::Initramfs { out } => cmd_initramfs(r, &out),
        Cmd::KernelElf { out } => cmd_kernel_elf(r, &out),
        Cmd::Qemu {
            kernel,
            initramfs,
            mem,
            timeout,
        } => cmd_qemu(&kernel, &initramfs, mem, timeout),
        Cmd::QemuDebug { kernel } => {
            check_qemu()?;
            let args = vec![
                "-machine".into(),
                "q35".into(),
                "-m".into(),
                "512M".into(),
                "-kernel".into(),
                kernel.display().to_string(),
                "-serial".into(),
                "stdio".into(),
                "-display".into(),
                "none".into(),
                "-s".into(),
                "-S".into(),
            ];
            println!("qemu-system-x86_64 {}", args.join(" "));
            let mut c = Proc::new("qemu-system-x86_64");
            c.args(&args);
            let st = c.status().map_err(|e| e.to_string())?;
            if !st.success() {
                return Err(format!("qemu exited {}", st));
            }
            Ok(())
        }
        Cmd::TestQemu => Err(
            "test-qemu: requires a linked kernel ELF; run kernel-elf then qemu --timeout 10".into(),
        ),
        Cmd::Status => {
            cmd_status(r);
            Ok(())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_hex8_usize() {
        assert_eq!(hex8_usize(0), *b"00000000");
        assert_eq!(hex8_usize(255), *b"000000ff");
        assert_eq!(hex8_usize(4096), *b"00001000");
    }

    #[test]
    fn test_push_newc_basic() {
        let mut buf = Vec::new();
        push_newc(&mut buf, "test.txt", b"hello", 0o644);

        // Check magic
        assert_eq!(&buf[0..6], b"070701");

        // Check namesize is at offset 94 (after magic + 11 fields of 8 bytes each)
        let namesize_offset = 6 + (11 * 8);
        let namesize_str = std::str::from_utf8(&buf[namesize_offset..namesize_offset + 8]).unwrap();
        assert_eq!(namesize_str, "00000009"); // "test.txt" is 8 chars + null = 9

        // Check filename appears in buffer
        assert!(buf.windows(8).any(|w| w == b"test.txt"));

        // Check data appears
        assert!(buf.windows(5).any(|w| w == b"hello"));
    }

    #[test]
    fn test_push_newc_alignment() {
        let mut buf = Vec::new();
        push_newc(&mut buf, "a", b"x", 0o644);
        let len1 = buf.len();
        assert_eq!(len1 % 4, 0, "Buffer length should be 4-byte aligned");
    }

    #[test]
    fn test_push_newc_trailer() {
        let mut buf = Vec::new();
        push_newc(&mut buf, "file", b"data", 0o644);
        push_newc_trailer(&mut buf);

        // Should end with TRAILER!!! entry
        assert!(buf.windows(10).any(|w| w == b"TRAILER!!!"));

        // Should be 512-byte aligned
        assert_eq!(buf.len() % 512, 0, "Archive should be 512-byte aligned");
    }

    #[test]
    fn test_qemu_args() {
        let kernel = PathBuf::from("/path/to/kernel.elf");
        let initramfs = PathBuf::from("/path/to/initramfs.cpio");
        let args = qemu_args(&kernel, &initramfs, 1024);

        assert!(args.contains(&"q35".to_string()));
        assert!(args.contains(&"1024M".to_string()));
        assert!(args.contains(&"/path/to/kernel.elf".to_string()));
        assert!(args.contains(&"/path/to/initramfs.cpio".to_string()));
        assert!(args.contains(&"stdio".to_string()));
        assert!(args.contains(&"none".to_string()));
        assert!(args.contains(&"-no-reboot".to_string()));
    }

    #[test]
    fn test_repo_path() {
        let root = PathBuf::from("/sigmaos");
        let kdir = repo(&root, "sigma-kernel");
        assert_eq!(kdir, PathBuf::from("/sigmaos/SigmaOS-sigma-kernel"));
    }

    #[test]
    fn test_root_resolution() {
        // Test that root() handles different scenarios
        let cli_root = Some(PathBuf::from("/custom/root"));
        let r = root(&cli_root);
        assert_eq!(r, PathBuf::from("/custom/root"));
    }

    #[test]
    fn test_hex8_usize_boundaries() {
        assert_eq!(hex8_usize(1), *b"00000001");
        assert_eq!(hex8_usize(0xdeadbeef), *b"deadbeef");
        // Values fitting in u32 stay 8 chars
        assert_eq!(hex8_usize(u32::MAX as usize), *b"ffffffff");
    }

    #[test]
    fn test_push_newc_empty_data() {
        let mut buf = Vec::new();
        push_newc(&mut buf, "empty", &[], 0o644);
        // Header + name(6) padded to 4 = 114 -> pad to 116? header 110 + "empty\0"=6 -> 116 (already mult of 4)
        assert_eq!(buf.len() % 4, 0);
        // filesz field (offset 6 + 6*8 = 54) should be "00000000"
        let fsz = std::str::from_utf8(&buf[54..62]).unwrap();
        assert_eq!(fsz, "00000000");
    }

    #[test]
    fn test_push_newc_mode_field() {
        let mut buf = Vec::new();
        push_newc(&mut buf, "x", b"y", 0o755);
        // mode is 2nd field: offset 6 + 8 = 14
        let mode = std::str::from_utf8(&buf[14..22]).unwrap();
        assert_eq!(mode, "000001ed"); // 0o755 = 493 = 0x1ed
    }

    #[test]
    fn test_push_newc_ino_field() {
        let mut buf = Vec::new();
        push_newc_ino(&mut buf, "f", b"d", 0o644, 42);
        // ino is 1st field: offset 6
        let ino = std::str::from_utf8(&buf[6..14]).unwrap();
        assert_eq!(ino, "0000002a"); // 42 = 0x2a
    }

    #[test]
    fn test_push_newc_multiple_entries() {
        let mut buf = Vec::new();
        push_newc(&mut buf, "a", b"1", 0o644);
        let after_first = buf.len();
        push_newc(&mut buf, "bb", b"22", 0o600);
        assert!(buf.len() > after_first);
        assert_eq!(buf.len() % 4, 0);
        // Both names present
        assert!(buf.windows(1).any(|w| w == b"a"));
        assert!(buf.windows(2).any(|w| w == b"bb"));
    }

    #[test]
    fn test_trailer_only_archive_aligned() {
        let mut buf = Vec::new();
        push_newc_trailer(&mut buf);
        assert_eq!(buf.len() % 512, 0);
        assert!(buf.windows(10).any(|w| w == b"TRAILER!!!"));
    }

    #[test]
    fn test_qemu_args_mem_formats() {
        let k = PathBuf::from("k");
        let i = PathBuf::from("i");
        for (mem, expect) in [(512u32, "512M"), (2048, "2048M"), (4096, "4096M")] {
            let args = qemu_args(&k, &i, mem);
            assert!(args.contains(&expect.to_string()), "mem {}", mem);
        }
    }
}
