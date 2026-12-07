fn compile(avx: bool) {
    let mut build = cc::Build::new();
    build
        .cpp(true)
        .std("c++17")
        .opt_level(3)
        .warnings(false)
        .define("NDEBUG", None)
        .define(
            "SP_OPEN",
            if avx {
                "stempilot_avx2_open"
            } else {
                "stempilot_demucs_open"
            },
        )
        .define(
            "SP_CLOSE",
            if avx {
                "stempilot_avx2_close"
            } else {
                "stempilot_demucs_close"
            },
        )
        .define(
            "SP_CLONE",
            if avx {
                "stempilot_avx2_clone"
            } else {
                "stempilot_demucs_clone"
            },
        )
        .define(
            "SP_SEGMENT",
            if avx {
                "stempilot_avx2_segment"
            } else {
                "stempilot_demucs_segment"
            },
        )
        .define("EIGEN_MPL2_ONLY", None)
        .define("EIGEN_DONT_PARALLELIZE", None)
        // Upstream uses int tensor dimensions. Every pinned-model tensor and
        // 7.8-second work buffer fits i32; this also avoids libc++ array<int/long> mismatches.
        .define("EIGEN_DEFAULT_DENSE_INDEX_TYPE", "int")
        .define("STEMPILOT_BOUNDED_CONV", None)
        .include("vendor/eigen")
        .include("vendor/demucs/src")
        .include("native")
        .file("native/bridge.cpp");
    for name in [
        "crosstransformer",
        "dsp",
        "encdec",
        "layers",
        "lstm",
        "model_inference",
        "model_load",
    ] {
        build.file(format!("vendor/demucs/src/{name}.cpp"));
    }
    // Kernels have separate Eigen AND demucs namespaces; no cross-ISA ODR/ABI mixing.
    // The runtime checks AVX2 + FMA before calling this optional kernel.
    if avx {
        build
            .define("get_fft_cfg", "stempilot_avx2_fft_cfg")
            .define("Eigen", "StemPilotEigenAvx2")
            .define("demucscpp", "StemPilotDemucsAvx2")
            .define("demucscpp_v3", "StemPilotDemucsV3Avx2");
        if build.get_compiler().is_like_msvc() {
            build.flag("/arch:AVX2");
        } else {
            build.flag("-mavx2").flag("-mfma");
        }
    }
    // No -march=native, AVX-512 requirement, or fast-math/NaN assumptions.
    build.flag_if_supported("-ffp-contract=off");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("android") {
        build.cpp_link_stdlib("c++_static");
        println!("cargo:rustc-link-lib=c++abi");
    }
    build.compile(if avx {
        "stempilot_demucs_avx2"
    } else {
        "stempilot_demucs"
    });
    println!("cargo:rerun-if-changed=native");
    println!("cargo:rerun-if-changed=vendor");
}

fn main() {
    compile(false);
    if std::env::var("CARGO_CFG_TARGET_ARCH").as_deref() == Ok("x86_64") {
        compile(true);
    }
}
