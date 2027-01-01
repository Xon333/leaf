use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use flate2::{Compression, write::GzEncoder};

struct Helper {
    name: &'static str,
    sources: &'static [&'static str],
    library: bool,
    what: &'static str,
}

const HELPERS: &[Helper] = &[
    Helper {
        name: "leaf-webkit-host",
        sources: &[
            "../../src/browser.swift",
            "../../src/rex-layout.swift",
            "../../src/browser/surface.swift",
            "../../src/browser/design-shot.swift",
            "../../src/pane-output.swift",
            "../../src/browser/main.swift",
        ],
        library: false,
        what: "the WebKit browser helper",
    },
    Helper {
        name: "leaf-sim-host",
        sources: &[
            "../../src/pane.swift",
            "../../src/rex-layout.swift",
            "../../src/scrcpy.swift",
            "../../src/simulator.swift",
            "../../src/simagent.swift",
            "../../src/pane-output.swift",
            "../../src/sim-surface.swift",
        ],
        library: true,
        what: "the iOS Simulator helper",
    },
    #[cfg(feature = "models")]
    Helper {
        name: "leaf-model-host",
        sources: &[
            "../../src/pane.swift",
            "../../src/rex-layout.swift",
            "../../src/model.swift",
            "../../src/model-surface.swift",
        ],
        library: true,
        what: "the 3D model viewer",
    },
    Helper {
        name: "leaf-captions",
        sources: &["../../src/captions.swift"],
        library: true,
        what: "the audio captions helper",
    },
    Helper {
        name: "leaf-links",
        sources: &["../../src/links.swift"],
        library: true,
        what: "the Leaf Links helper",
    },
];

fn main() {
    println!(
        "cargo:rustc-env=LEAF_TARGET={}",
        env::var("TARGET").expect("Cargo sets TARGET")
    );
    let out = PathBuf::from(env::var_os("OUT_DIR").expect("Cargo sets OUT_DIR"));
    std::thread::scope(|scope| {
        for (name, source) in [
            ("pele.js.gz", "../../vendor/pele/pele.global.js"),
            ("react-grab.js.gz", "../../vendor/react-grab/react-grab.js"),
        ] {
            println!("cargo:rerun-if-changed={source}");
            let target = out.join(name);
            scope.spawn(move || pack(Path::new(source), &target).expect("pack a bundled script"));
        }
        native_helpers(&out);
    });
}

fn is_release() -> bool {
    env::var("PROFILE").as_deref() == Ok("release")
}

fn pack(source: &Path, target: &Path) -> std::io::Result<()> {
    let mut input = fs::File::open(source)?;
    let output = fs::File::create(target)?;
    if input.metadata()?.len() != 0 {
        let level = if is_release() {
            Compression::best()
        } else {
            Compression::none()
        };
        let mut encoder = GzEncoder::new(output, level);
        std::io::copy(&mut input, &mut encoder)?;
        encoder.finish()?;
    }
    Ok(())
}

fn pack_helper(out: &Path, name: &str) {
    pack(&out.join(name), &out.join(format!("{name}.gz"))).expect("pack a native helper");
}

fn native_helpers(out: &Path) {
    for helper in HELPERS {
        for source in helper.sources {
            println!("cargo:rerun-if-changed={source}");
        }
    }
    println!("cargo:rerun-if-changed={DUO_HINGE_SOURCE}");
    println!("cargo:rerun-if-env-changed=MACOSX_DEPLOYMENT_TARGET");
    let target = env::var("TARGET").expect("Cargo sets TARGET");

    let Some(arch) = target.strip_suffix("-apple-darwin") else {
        for name in HELPERS.iter().map(|h| h.name).chain([DUO_HINGE]) {
            fs::write(out.join(name), []).expect("write an empty helper");
            pack_helper(out, name);
        }
        return;
    };
    let arch = if arch == "aarch64" { "arm64" } else { arch };
    let triple = format!("{arch}-apple-macos13.0");
    let any_failed = std::thread::scope(|scope| {
        let hinge = scope.spawn(|| {
            let output = out.join(DUO_HINGE);
            let built = compile_duo_hinge(arch, &output);
            if !built {
                fs::write(&output, []).expect("write an empty helper");
            }
            pack_helper(out, DUO_HINGE);
            built
        });
        let helpers: Vec<_> = HELPERS
            .iter()
            .map(|helper| {
                let triple = &triple;
                scope.spawn(move || {
                    let output = out.join(helper.name);
                    let built = compile(triple, helper, &output);
                    if !built {
                        fs::write(&output, []).expect("write an empty helper");
                    }
                    pack_helper(out, helper.name);
                    built
                })
            })
            .collect();
        let join = |handle: std::thread::ScopedJoinHandle<'_, bool>| {
            handle
                .join()
                .unwrap_or_else(|panic| std::panic::resume_unwind(panic))
        };
        let mut built = join(hinge);
        for handle in helpers {
            built &= join(handle);
        }
        !built
    });
    if any_failed {
        println!("cargo:rerun-if-env-changed=DEVELOPER_DIR");
        for swiftc in [
            "/Library/Developer/CommandLineTools/usr/bin/swiftc",
            "/Applications/Xcode.app/Contents/Developer/Toolchains/XcodeDefault.xctoolchain/usr/bin/swiftc",
        ] {
            println!("cargo:rerun-if-changed={swiftc}");
        }
        println!(
            "cargo:rerun-if-changed=/Applications/Xcode.app/Contents/Developer/Platforms/iPhoneSimulator.platform/Developer/SDKs/iPhoneSimulator.sdk"
        );
    }
}

const DUO_HINGE: &str = "leaf-duo-hinge";
const DUO_HINGE_SOURCE: &str = "../../src/duo-hinge.m";

fn compile_duo_hinge(arch: &str, output: &Path) -> bool {
    let opt = if is_release() { "-O2" } else { "-O0" };
    let result = Command::new("xcrun")
        .args([
            "-sdk",
            "iphonesimulator",
            "clang",
            opt,
            "-fobjc-arc",
            "-target",
        ])
        .arg(format!("{arch}-apple-ios17.0-simulator"))
        .args([
            "-framework",
            "Foundation",
            "-framework",
            "IOKit",
            DUO_HINGE_SOURCE,
            "-o",
        ])
        .arg(output)
        .env_remove("MACOSX_DEPLOYMENT_TARGET")
        .env_remove("IPHONEOS_DEPLOYMENT_TARGET")
        .status();
    let failed = !matches!(&result, Ok(status) if status.success());
    if failed && env::var_os("CI").is_some() {
        panic!("could not compile {DUO_HINGE_SOURCE} for the iOS Simulator: {result:?}");
    }
    match result {
        Ok(status) if status.success() => true,
        Ok(status) => {
            println!(
                "cargo:warning=the iPhone Duo hinge helper failed to compile ({status}); the Duo's iOS will stay on its cover screen in this build"
            );
            false
        }
        Err(error) => {
            println!(
                "cargo:warning=xcrun wasn't found ({error}); the iPhone Duo hinge helper will be unavailable. Install Xcode with the iOS Simulator SDK."
            );
            false
        }
    }
}

fn compile(triple: &str, helper: &Helper, output: &Path) -> bool {
    let what = helper.what;
    let opt = if is_release() { "-O" } else { "-Onone" };
    let mut command = Command::new("xcrun");
    command.args(["swiftc", opt, "-swift-version", "5", "-target", triple]);
    if helper.library {
        command.arg("-parse-as-library");
    }
    let result = command
        .args(helper.sources)
        .arg("-o")
        .arg(output)
        .env_remove("MACOSX_DEPLOYMENT_TARGET")
        .status();
    let failed = match &result {
        Ok(status) => !status.success(),
        Err(_) => true,
    };
    if failed && env::var_os("CI").is_some() {
        panic!(
            "could not compile {} for {triple}: {result:?}",
            helper.sources.join(" ")
        );
    }
    match result {
        Ok(status) if status.success() => return true,
        Ok(status) => println!(
            "cargo:warning={what} failed to compile ({status}); it will be unavailable in this build"
        ),
        Err(error) => println!(
            "cargo:warning=Apple's Swift toolchain wasn't found ({error}); {what} will be unavailable. Install the Xcode Command Line Tools with `xcode-select --install`."
        ),
    }
    false
}
