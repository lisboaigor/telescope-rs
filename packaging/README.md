# Packaging

What each system installs. `.github/workflows/release.yml` builds everything and attaches it to the
release; it also runs, without publishing, on a pull request that changes the packaging.

| Package | Where it is described | How it is checked |
| --- | --- | --- |
| `.tar.gz`, `.zip` | `release.yml` | They are what the others are made of |
| `.deb`, `.rpm` | `crates/tui/Cargo.toml` | Installed on Ubuntu and on Fedora |
| Windows installer | `windows/tscope.iss` | Installed and run |
| Arch, `tscope-bin` | `aur/PKGBUILD` | Built and installed on Arch, x86_64 |
| winget | `winget/` | Not checked |

`PKGBUILD`, `.SRCINFO` and the winget manifests need the checksums of the release, so
`generate.sh` fills them in at the end of it.

Sending them to the AUR and to [winget-pkgs](https://github.com/microsoft/winget-pkgs) is done by
hand, with the accounts of the maintainer.

## crates.io

The last job of the release publishes `tscope-core`, `tscope-editor` and `tscope`, and skips what
is already there. It needs no secret: each of the three crates has to name this repository and
`release.yml` as a [trusted publisher](https://crates.io/docs/trusted-publishing), once, in its
settings on crates.io. The first version of a crate cannot be published this way.
