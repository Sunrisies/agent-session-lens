use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

const PLACEHOLDER: &str = r#"<!doctype html>
<html lang="zh-CN"><head><meta charset="utf-8"><title>Agent 会话总览</title>
<style>body{background:#0b0c0e;color:#e6e7eb;font:14px/1.6 system-ui,"Segoe UI",sans-serif;display:grid;place-items:center;height:100vh;margin:0}
div{max-width:560px;padding:24px;border:1px solid #2a2d33;border-radius:12px}code{color:#8ab4ff}</style></head>
<body><div><h1>前端尚未构建</h1>
<p>请在 <code>web/</code> 目录执行 <code>npm install &amp;&amp; npm run build</code>，然后重新编译本程序。</p>
<p>或者移除 <code>ASL_SKIP_WEB_BUILD=1</code> 环境变量让构建脚本自动完成。</p></div></body></html>"#;

fn main() {
    let manifest = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap());
    let web = manifest.join("web");
    let dist = web.join("dist");

    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=web/src");
    println!("cargo:rerun-if-changed=web/index.html");
    println!("cargo:rerun-if-changed=web/package.json");
    // 前端产物换哈希后，旧的 assets.rs 会指向已删除的文件；必须跟着 dist 变化重建。
    println!("cargo:rerun-if-changed=web/dist");
    println!("cargo:rerun-if-env-changed=ASL_SKIP_WEB_BUILD");

    if env::var_os("ASL_SKIP_WEB_BUILD").is_none() && needs_build(&web, &dist) {
        run_npm_build(&web);
    }

    write_assets(&dist);
}

fn needs_build(web: &Path, dist: &Path) -> bool {
    let index = dist.join("index.html");
    if !index.exists() {
        return web.join("package.json").exists();
    }
    let Ok(index_mtime) = index.metadata().and_then(|m| m.modified()) else {
        return true;
    };
    for rel in ["src", "index.html", "vite.config.ts", "package.json"] {
        let p = web.join(rel);
        if p.is_file() {
            if let Ok(m) = p.metadata().and_then(|m| m.modified()) {
                if m > index_mtime {
                    return true;
                }
            }
        } else if p.is_dir() && newer_than(&p, index_mtime) {
            return true;
        }
    }
    false
}

fn newer_than(dir: &Path, reference: std::time::SystemTime) -> bool {
    let Ok(entries) = fs::read_dir(dir) else {
        return false;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let Ok(meta) = entry.metadata() else { continue };
        if let Ok(m) = meta.modified() {
            if m > reference {
                return true;
            }
        }
        if meta.is_dir() && newer_than(&path, reference) {
            return true;
        }
    }
    false
}

fn run_npm_build(web: &Path) {
    let npm = if cfg!(windows) { "npm.cmd" } else { "npm" };
    if !web.join("node_modules").exists() {
        println!("cargo:warning=安装前端依赖 (npm install)");
        let _ = Command::new(npm).args(["install"]).current_dir(web).status();
    }
    println!("cargo:warning=构建前端 (npm run build)");
    match Command::new(npm).args(["run", "build"]).current_dir(web).status() {
        Ok(status) if status.success() => {}
        _ => println!(
            "cargo:warning=前端构建失败，将使用占位页面。请在 web/ 目录手动运行 npm run build"
        ),
    }
}

fn write_assets(dist: &Path) {
    let out_dir = PathBuf::from(env::var("OUT_DIR").unwrap());
    let target = out_dir.join("assets.rs");
    let mut entries: Vec<(String, PathBuf)> = Vec::new();

    if dist.join("index.html").exists() {
        collect(dist, dist, &mut entries);
    } else {
        let placeholder = out_dir.join("placeholder-index.html");
        let _ = fs::write(&placeholder, PLACEHOLDER);
        entries.push(("index.html".to_string(), placeholder));
    }

    entries.sort_by(|a, b| a.0.cmp(&b.0));
    let mut src = String::from("pub static ASSETS: &[(&str, &[u8])] = &[\n");
    for (key, path) in &entries {
        src.push_str(&format!(
            "    ({:?}, include_bytes!({:?})),\n",
            key,
            path.to_string_lossy()
        ));
    }
    src.push_str("];\n");
    fs::write(target, src).expect("写入 assets.rs 失败");
}

fn collect(base: &Path, dir: &Path, out: &mut Vec<(String, PathBuf)>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let Ok(meta) = entry.metadata() else { continue };
        if meta.is_dir() {
            collect(base, &path, out);
        } else if meta.is_file() {
            let Ok(rel) = path.strip_prefix(base) else {
                continue;
            };
            let key = rel.to_string_lossy().replace('\\', "/");
            out.push((key, path));
        }
    }
}
