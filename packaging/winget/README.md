# WinGet packaging for Coding Assistant

WinGet installs `HunterBown.Coding Assistant` as the portable x64 command `coding-assistant`. It uses the legacy asset filename `coding-assistant-tui-windows-x64.exe` and declares the Microsoft Visual C++ 2015+ x64 runtime dependency. The local manifest targets 0.10.5; the public WinGet package may lag GitHub Releases while Microsoft reviews each submission. The release also provides a separate NSIS installer and native ARM64 archives. [Published manifests](https://github.com/microsoft/winget-pkgs/tree/master/manifests/h/HunterBown/CodingAssistant)

## Prepare a manifest

Run the generator with the release version and its checksum directory. It selects the exact portable executable from `coding-assistant-artifacts-sha256.txt` and updates `packaging/winget/HunterBown.CodingAssistant.yaml`.

```bash
./packaging/winget/generate-winget-manifest.sh X.Y.Z /path/to/release-assets
```

Validate the resulting singleton on Windows.

```powershell
winget validate --manifest packaging/winget/HunterBown.CodingAssistant.yaml
```

Microsoft maintains the public package as a multi-file manifest. A separately approved submission updates that package using the verified installer URL, hash, architecture and command. [Published manifests](https://github.com/microsoft/winget-pkgs/tree/master/manifests/h/HunterBown/CodingAssistant)

## FreeBSD

FreeBSD has no prebuilt GitHub Release asset (see `docs/INSTALL.md` § FreeBSD). Install via Cargo:

```bash
pkg install -y rust pkgconf  # or ports-mgmt/pkg
cargo install coding-assistant-cli --locked   # provides `coding-assistant`
```

The npm wrapper on FreeBSD exits with `Unsupported platform: freebsd` and points to the Cargo path.
A native `pkg install coding-assistant` port is tracked as a follow-up to #1097 — contributions welcome
under `packaging/freebsd/`.
