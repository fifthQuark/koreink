# Packages

Kore Ink's packages for Debian and Alpine (docs/09 "Packages"). Both build from this repository with the
distribution's own Rust, offline, from a vendored `CARGO_HOME` (`cargo fetch --locked` once, with network).
`scripts/install.sh` puts everything in place for both, so the two stay the same.

| Package | Holds |
|---|---|
| `koreink` | The compositor, `koreinkctl`, `koreink-session`, the session file for login managers, the default readers list, panel profiles, page button files, the update helper and its polkit files (D82) |
| `koreink-shell` | The shell, the OPDS catalog plugin, themes, keyboard app files, English and Hebrew text |
| `koreink-adapter-epdd` | The refresh adapter for devices that run `epdd`. Only for those devices |

The compositor is built without the nested development window, which needs GL (D42).

## Debian

```sh
ln -s packaging/debian debian
CARGO_HOME=/path/to/vendored/cargo dpkg-buildpackage -b -us -uc
```

## Alpine and Nura

```sh
cd packaging/alpine
CARGO_HOME=/path/to/vendored/cargo abuild -r
```

## Starting a session

A login manager lists **Kore Ink** from `/usr/share/wayland-sessions/koreink.desktop`, which runs
`koreink-session`. From a text console, run `koreink-session` by hand. It starts the compositor on the real
screen, which starts the shell and any installed refresh adapter, and starts each again if it stops,
waiting longer after each crash. When no session bus is running, as on a text console or with greetd on
OpenRC, `koreink-session` starts one with `dbus-run-session`: the on-screen keyboard needs it to show
itself, and the shell to save settings. The Alpine shell package depends on squeekboard, since Alpine has
no Recommends; the Debian one recommends it.

The `Maintainer` line in `debian/control` is a placeholder until the owner chooses one.

## Update files

Settings > About > Update Kore Ink installs an update file (D82). Make one from a build's packages:

```sh
# Alpine and Nura: abuild's key, which abuild-keygen -a -i also put in /etc/apk/keys
scripts/make-update.sh ~/.abuild/*.rsa ~/packages/packaging/aarch64/koreink-*0.1.0-r4.apk
# Debian: any RSA key whose public half is in /etc/koreink/update-keys/ on the device
scripts/make-update.sh update-key.rsa ../koreink*_0.1.0+r4_arm64.deb
```

Each build that is to update a device needs a higher release: `pkgrel` in `alpine/APKBUILD`, and a new
`debian/changelog` entry with the same number. Copy the `.tar` it prints to the device and pick it in
Settings. Leave out a package the device should not have, such as `koreink-adapter-epdd`, or keep it:
only packages already installed are updated.

## Releases and koreink.org

koreink.org is built from the packages by the **Release** workflow (Actions > Release > Run workflow), which
runs the scripts in `scripts/release/` (D90):

| Script | Runs in | Does |
|---|---|---|
| `apk.sh OUT REPO...` | `ci/Containerfile.alpine` | Builds and signs the Alpine packages of each repository (Kore Ink and Kore Ink Reader) with abuild, into `OUT/ARCH/` with a signed `APKINDEX.tar.gz` |
| `deb.sh OUT REPO...` | `ci/Containerfile.debian` | Builds the Debian packages of each repository into `OUT/` |
| `site.sh SITE APKDIR DEBDIR WEBSITE` | `debian:forky` | Builds the site, a file host with no pages: `install.sh` from a koreink-website checkout (`WEBSITE`), both repositories, two update files for each distribution and processor (Kore Ink's, and Kore Ink Reader's as its own entry), `updates/index.toml` with its signature, and an `index.html` that lists every file |

The workflow needs these repository secrets:

| Secret | What |
|---|---|
| `ALPINE_KEY` | The RSA private key (PEM) from `abuild-keygen`. It signs the Alpine packages, the update files and their list |
| `ALPINE_KEY_NAME` | Its file name, such as `koreink-61a2b3c4.rsa`. Devices keep the public half as `/etc/apk/keys/NAME.pub` |
| `DEB_GPG_KEY` | An armoured GPG private key (`gpg --armor --export-secret-keys`) that signs the apt repository |
| `DEB_GPG_PASSPHRASE` | Its passphrase, or empty |
| `READER_TOKEN` | Only while Kore Ink Reader's repository is private: a token that can read it |
| `WEBSITE_TOKEN` | A token that can read koreink-website and push to it (Contents: read and write), for its `pages` branch |

Also commit the public half of `ALPINE_KEY` to `data/update-keys/` (its README says how), so that Debian devices
trust the site's updates too. The site is always kept as the run's `site` artifact. When **publish** is ticked,
the workflow replaces koreink-website's `pages` branch with it, as one commit, so old releases' packages do not stay
in that repository's history. It also makes a release on this repository's Releases page, tagged
`v<pkgver>-r<pkgrel>` from `packaging/alpine/APKBUILD` (such as `v0.1.0-r12`) on the commit that was built, with a zip
of the packages for each distribution and processor and the update files. Run again with the same release number,
it replaces that release's files and keeps its tag. To serve it, make koreink-website public and set its Settings > Pages to deploy from
the `pages` branch, with `koreink.org` as the custom domain. Make the source repositories public before the first published release
too: Kore Ink Reader is AGPL-3.0, so its source has to be offered with its packages. Raise the release (`pkgrel` and
`debian/changelog`) before each run, as for an update file.

**Testing versions (D97).** Run the workflow with **channel** set to `testing` to publish to koreink.org/testing instead:
`site.sh` builds it with `CHANNEL=testing`, and `scripts/release/pages.sh PAGES SITE CHANNEL` puts it under `testing/` of
the `pages` branch while keeping the normal site, and the other way round. Devices set to Settings > Update Kore Ink >
Update Channel > Testing read both lists and get the newest; `https://koreink.org/testing/install.sh` installs from the testing
repositories. The release is marked as a pre-release. A version number belongs to one commit: raise `pkgrel` for a
testing version as for any release, or the workflow stops before publishing. To make a tested build the normal
release, publish the same commit again with **channel** `normal`; its release then becomes a full one.

To try the scripts without the real keys, make throwaway ones and give them the same names:

```sh
openssl genrsa -out test.rsa 2048
export ALPINE_KEY="$(cat test.rsa)" ALPINE_KEY_NAME=koreink-test.rsa
```

and `SITE_URL=http://192.168.1.5:8000` for a copy of the site served on your own network
(`KOREINK_UPDATE_INDEX=http://192.168.1.5:8000/updates/index.toml` points Settings at it, and
`KOREINK_UPDATE_TESTING_INDEX=http://192.168.1.5:8000/testing/updates/index.toml` at a testing copy), with a koreink-website
checkout as the last argument of `site.sh`.
