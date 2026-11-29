"""Build the Gotham Knights Fixes release: payload + one-file installer exe.

Steps
 1. download UE4SS v3.0.1 (official GitHub release) and its MIT LICENSE, verify hashes
 2. patch UE4SS.dll for the Gotham Knights FUObjectArray layout (tools/patch_ue4ss_listeners.py),
    verify the patched hash
 3. write release UE4SS-settings.ini (no console, no hot reload, engine 4.25, no UObject cache)
 4. copy the TightControls mod with DEV-BEGIN/DEV-END blocks stripped and no exec.lua
 5. write manifest.json (sha256 of every file), pack build/payload.zip (deflate)
 6. cargo build --release of the Rust installer (embeds payload.zip), copy to dist/

usage: python installer/build_release.py   ->  dist/GothamKnightsFixes-Setup-<ver>.exe
"""
import hashlib
import io
import os
import json
import re
import shutil
import subprocess
import sys
import urllib.request
import zipfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
BUILD = ROOT / "build"
PAYLOAD = BUILD / "payload"
FILES = PAYLOAD / "files"
CACHE = BUILD / "cache"
VERSION = "1.0.0"

UE4SS_ZIP_URL = "https://github.com/UE4SS-RE/RE-UE4SS/releases/download/v3.0.1/UE4SS_v3.0.1.zip"
UE4SS_LICENSE_URL = "https://raw.githubusercontent.com/UE4SS-RE/RE-UE4SS/v3.0.1/LICENSE"
UE4SS_ZIP_SHA256 = "4b47d4bceddd2f561a4e395bfa00924ccfc945af576a2d0c613e6537846c57ec"
UE4SS_DLL_SHA256 = "8ac18fbffc1ef96b0662d4a2d537b3f224c26d65caaba7989a9404c566102b26"
UE4SS_DLL_PATCHED_SHA256 = "48c111558f27d14e8aadead446be6fd1c8f2927dd9c25321e493fd2725d45fdf"

SETTINGS = {
    "ConsoleEnabled": "1",  # console window = visible proof that the loader and mod started
    "GuiConsoleEnabled": "0",
    "GuiConsoleVisible": "0",
    "EnableHotReloadSystem": "0",
    "bUseUObjectArrayCache": "false",  # its listeners need the patched offsets; keep it off anyway
    "MajorVersion": "4",
    "MinorVersion": "25",
    "GraphicsAPI": "dx11",
}


def sha256(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


def fetch(url: str, name: str) -> bytes:
    CACHE.mkdir(parents=True, exist_ok=True)
    p = CACHE / name
    if not p.exists():
        print("download", url)
        req = urllib.request.Request(url, headers={"User-Agent": "gk-fixes-build"})
        with urllib.request.urlopen(req, timeout=120) as r:
            p.write_bytes(r.read())
    return p.read_bytes()


def strip_dev(lua: str) -> str:
    out = re.sub(r"\n-- DEV-BEGIN.*?\n-- DEV-END\n", "\n", lua, flags=re.S)
    if "DEV-BEGIN" in out or "exec.lua" in out:
        raise SystemExit("DEV block stripping failed")
    return out


def patch_settings(text: str) -> str:
    for key, val in SETTINGS.items():
        text, n = re.subn(rf"^({re.escape(key)}\s*=).*$", rf"\g<1> {val}", text, flags=re.M)
        if n != 1:
            raise SystemExit(f"setting {key} found {n} times in UE4SS-settings.ini")
    return text


def main():
    if BUILD.exists():
        shutil.rmtree(PAYLOAD, ignore_errors=True)
    FILES.mkdir(parents=True)

    # 1. UE4SS
    zdata = fetch(UE4SS_ZIP_URL, "UE4SS_v3.0.1.zip")
    if sha256(zdata) != UE4SS_ZIP_SHA256:
        raise SystemExit("UE4SS zip hash mismatch")
    z = zipfile.ZipFile(io.BytesIO(zdata))
    dll = z.read("UE4SS.dll")
    if sha256(dll) != UE4SS_DLL_SHA256:
        raise SystemExit("UE4SS.dll hash mismatch")
    (FILES / "dwmapi.dll").write_bytes(z.read("dwmapi.dll"))
    (FILES / "UE4SS-settings.ini").write_text(patch_settings(z.read("UE4SS-settings.ini").decode("utf-8")),
                                              encoding="utf-8")
    lic = fetch(UE4SS_LICENSE_URL, "UE4SS-LICENSE.txt")
    (PAYLOAD / "licenses").mkdir(exist_ok=True)
    (PAYLOAD / "licenses" / "UE4SS-LICENSE.txt").write_bytes(lic)

    # 2. patch UE4SS.dll
    work = CACHE / "UE4SS.dll"
    work.write_bytes(dll)
    subprocess.run([sys.executable, str(ROOT / "tools" / "patch_ue4ss_listeners.py"), str(work), "--write"],
                   check=True)
    patched = work.read_bytes()
    if sha256(patched) != UE4SS_DLL_PATCHED_SHA256:
        raise SystemExit("patched UE4SS.dll hash mismatch")
    (FILES / "UE4SS.dll").write_bytes(patched)

    # 3. mod (release build)
    src = ROOT / "mod" / "TightControls"
    dst = FILES / "Mods" / "TightControls"
    (dst / "Scripts").mkdir(parents=True)
    lua = (src / "Scripts" / "main.lua").read_text(encoding="utf-8")
    (dst / "Scripts" / "main.lua").write_text(strip_dev(lua), encoding="utf-8")
    shutil.copy2(src / "tune.txt", dst / "tune.txt")

    # 4. manifest
    files = {}
    for p in sorted(FILES.rglob("*")):
        if p.is_file():
            files[p.relative_to(FILES).as_posix()] = sha256(p.read_bytes())
    (PAYLOAD / "manifest.json").write_text(json.dumps({"version": VERSION, "files": files}, indent=2),
                                           encoding="utf-8")
    print(f"payload: {len(files)} files")
    for k in files:
        print("  ", k)

    # 5. payload.zip (embedded into the Rust installer with include_bytes!)
    zpath = BUILD / "payload.zip"
    with zipfile.ZipFile(zpath, "w", zipfile.ZIP_DEFLATED, compresslevel=9) as zf:
        zf.write(PAYLOAD / "manifest.json", "manifest.json")
        for rel in files:
            zf.write(FILES / rel, f"files/{rel}")
    print(f"payload.zip: {zpath.stat().st_size / 1e6:.1f} MB")

    # 6. Rust installer
    inst = ROOT / "installer"
    # strip local paths (user profile, project folder) from panic/debug strings in the exe
    cargo_home = Path(os.environ.get("CARGO_HOME", Path.home() / ".cargo"))
    env = dict(os.environ)
    env["RUSTFLAGS"] = " ".join([
        f"--remap-path-prefix={cargo_home}=cargo",
        f"--remap-path-prefix={ROOT}=src",
        f"--remap-path-prefix={Path.home()}=home",
        "-C link-arg=/PDBALTPATH:%_PDB%",
    ])
    subprocess.run(["cargo", "test", "--release", "--quiet"], cwd=inst, check=True, env=env)
    subprocess.run(["cargo", "build", "--release"], cwd=inst, check=True, env=env)
    exe = inst / "target" / "release" / "GothamKnightsFixes-Setup.exe"
    dist = ROOT / "dist"
    dist.mkdir(exist_ok=True)
    out = dist / f"GothamKnightsFixes-Setup-{VERSION}.exe"
    shutil.copy2(exe, out)
    print(f"built {out} ({out.stat().st_size / 1e6:.1f} MB)")

if __name__ == "__main__":
    main()
