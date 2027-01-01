# Releasing Shunno Browser

Every push to `main` builds `ShunnoBrowser.exe` on Windows, runs the tests and publishes it with
`latest.json` to the rolling `latest` release. Installed copies read `latest.json` daily.

## 1. Signed auto-update (free, do this once)

Until this is done the browser only *tells* users that a new version exists; it never installs one.

1. On a trusted computer with Python: `pip install cryptography`, then
   `python scripts/sign_update.py genkey`. (Only key generation uses Python. CI signs with the
   Rust tool `src/bin/sign_update.rs`, which refuses to sign when the key does not match
   `UPDATE_PUBLIC_KEY_HEX`, so a wrong secret fails the build instead of publishing an update that
   no installed copy accepts.)
2. GitHub, repo Settings, Secrets and variables, Actions, New repository secret:
   name `UPDATE_SIGNING_KEY`, value = the whole text of `update_signing_key.pem`.
3. Paste the printed public key hex into `UPDATE_PUBLIC_KEY_HEX` in `src/updater.rs` and push.
4. Store `update_signing_key.pem` offline (USB stick, password manager) and delete it from the computer.
   Never commit it. If it is lost, ship a release with a new public key while the old key still works.

From then on each release's manifest is Ed25519-signed; the browser downloads the EXE, checks the
signed SHA-256, swaps it in (the old EXE is kept as `ShunnoBrowser.old.exe` until the next start)
and offers **Restart to update**. A tampered manifest, EXE or download link is rejected.

## 2. Code signing (removes the SmartScreen "unknown publisher" warning)

Status: the release EXE is **not** Authenticode signed. The update manifest (section 1) is signed and
is a separate mechanism. Options, checked against Microsoft's and SignPath's pages in November 2026:

| Route | Cost | Fit for this project |
| --- | --- | --- |
| Microsoft Artifact Signing | about USD 10 per month | Individual developers only in the USA and Canada; organizations in the USA, Canada, EU and UK. Not available from Bangladesh. |
| SignPath Foundation | free | Requires an OSI approved open source license (no dual licensing) and a public repository. Windows then shows SignPath Foundation as the publisher. The repo's `LICENSE` is proprietary, so it does not qualify unless the license changes. Decision taken: keep the proprietary license, so this route is not used. |
| Commercial OV certificate | roughly USD 150 to 500 per year | Works worldwide. Keys live in a hardware token or the CA's cloud vault, not a downloadable PFX. |

What remains is a commercial OV certificate with a cloud signing service. The workflow's
`Sign EXE (Authenticode)` step only works with a PFX (secrets `WINDOWS_PFX_BASE64` and
`WINDOWS_PFX_PASSWORD`), which most CAs no longer issue. Once a CA is chosen, replace that step with the
CA's own signing action or command; the rest of the workflow needs no change.

- Signing must run before the manifest step (it changes the EXE hash); the workflow already orders it so.
- A new publisher still shows SmartScreen warnings until the file builds reputation, even when signed.

## 3. Before each release

- Bump `version` in `Cargo.toml` and `APP_VERSION` in `src/state.rs` (updates compare these numbers).
  The new number must be higher than every published one: installed copies ignore a lower version,
  so a renumbering such as 2.x to 1.0.0 would stop all of them from updating.
- Add a `CHANGELOG.md` entry.
- The licenses of the crates (`THIRD_PARTY_LICENSES.txt`) are collected and published by CI (`scripts/licenses.py`).
- `python tests/page/run.py` and, on Windows, a look at the EXE: a video on YouTube, a download, a sign in with a pop-up window.

## 4. The scriptlets' sources

`adblock-resources.json` is put together from two commits named in `.github/workflows/main.yml` and signed with the update key, so move them with care. The aim is what Brave uses:

- uBlock Origin: the commit of `submodules/uBlock` in https://github.com/brave/brave-core-crx-packager (a mirror of uBlock Origin; name the same version in gorhill/uBlock).
- Brave's own resources: the head of https://github.com/brave/adblock-resources.

Look at what changed between the old and the new commit before you change the names. New rules in the lists can name scriptlets an old file does not have; those rules are then ignored.

## Keep releasing

The signed update information ends 180 days after it was made. If no release follows, installed copies report that they have no current update information. Publishing any new build renews it.

## Checking where a build came from

`gh attestation verify ShunnoBrowser.exe -R asanaim/ShunnoBrowser`
