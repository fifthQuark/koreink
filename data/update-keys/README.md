# Keys for updates from koreink.org

Public keys (`*.pub`, PEM) whose updates Settings > About > Update Kore Ink trusts (D90). The packages
put them in `/usr/share/koreink/update-keys/`, beside the device owner's own keys in
`/etc/koreink/update-keys/`.

Put here the public half of the key that signs the site's updates and its Alpine repository (the
`ALPINE_KEY` secret of the release workflow, an RSA key such as `abuild-keygen` makes), named as the
`ALPINE_KEY_NAME` secret says, such as `koreink-61a2b3c4.rsa.pub`. Only the public half ever goes in this
folder.

A device that installed a build from before the key was added trusts the site's updates once the key is
in `/etc/koreink/update-keys/` or, on Alpine and Nura, in `/etc/apk/keys/` (where `install.sh` from the
site puts it).
