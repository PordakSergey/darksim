//! Скрипт сборки. Cargo запускает его перед компиляцией проекта.
//!
//! Видеокарта не понимает GLSL напрямую: Vulkan принимает шейдеры в двоичном
//! формате SPIR-V. Здесь мы превращаем `shaders/*` в `.spv` программой `glslc`
//! из Vulkan SDK. Результат лежит в OUT_DIR и вшивается в exe.

use std::{
    env, fs,
    path::{Path, PathBuf},
    process::Command,
};

const SHADERS: [&str; 18] = [
    "scene.vert",
    "scene.frag",
    "water.vert",
    "water.frag",
    "fire.vert",
    "fire.frag",
    "smoke.vert",
    "smoke.frag",
    "rain.vert",
    "rain.frag",
    "shadow.vert",
    "shadow_foliage.frag",
    "fullscreen.vert",
    "bloom_down.frag",
    "bloom_up.frag",
    "composite.frag",
    "text.vert",
    "text.frag",
];

fn main() {
    println!("cargo::rerun-if-changed=build.rs");
    println!("cargo::rerun-if-env-changed=VULKAN_SDK");
    // Вся папка: шейдеры подключают общие файлы .glsl.
    println!("cargo::rerun-if-changed=shaders");

    let glslc = find_glslc();
    let out_dir = PathBuf::from(env::var("OUT_DIR").expect("OUT_DIR задаёт Cargo"));

    for name in SHADERS {
        let source = Path::new("shaders").join(name);

        let output = Command::new(&glslc)
            .arg("--target-env=vulkan1.3")
            .arg("-O")
            .arg(&source)
            .arg("-o")
            .arg(out_dir.join(format!("{name}.spv")))
            .output()
            .unwrap_or_else(|e| {
                panic!(
                    "Не удалось запустить {}: {e}. Установлен ли Vulkan SDK?",
                    glslc.display()
                )
            });

        if !output.status.success() {
            panic!(
                "Ошибка в шейдере {name}:\n{}",
                String::from_utf8_lossy(&output.stderr)
            );
        }
    }
}

/// Ищет glslc: сначала по VULKAN_SDK, затем в стандартной папке установки
/// (переменная не видна программам, открытым до установки SDK), затем в PATH.
fn find_glslc() -> PathBuf {
    let exe = format!("glslc{}", env::consts::EXE_SUFFIX);

    if let Some(sdk) = env::var_os("VULKAN_SDK") {
        for bin in ["Bin", "bin"] {
            let path = Path::new(&sdk).join(bin).join(&exe);
            if path.exists() {
                return path;
            }
        }
    }

    if let Ok(versions) = fs::read_dir("C:/VulkanSDK") {
        let newest = versions
            .flatten()
            .map(|entry| entry.path().join("Bin").join(&exe))
            .filter(|path| path.exists())
            .max();
        if let Some(path) = newest {
            return path;
        }
    }

    PathBuf::from(exe)
}
