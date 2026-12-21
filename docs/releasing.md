# Make a release

1. Write the new version in `[workspace.package]` in `Cargo.toml`. The app, the About page and the settings use this number.
2. Run `cargo check`, so that `Cargo.lock` has the new version.
3. Move the lines from "Unreleased" in `CHANGELOG.md` to a new heading with the version and the date.
4. Merge the change, then make a tag:

```bash
git tag v0.1.0 && git push origin v0.1.0
```

The [release workflow](../.github/workflows/release.yml) then builds one app for Apple silicon and Intel, makes a ZIP file, a list with checksums and a [proof of origin](https://docs.github.com/actions/security-for-github-actions/using-artifact-attestations), and saves them as a **draft**. Look at the draft, write the notes, and publish it by hand.

Start the workflow by hand (Actions → Release → Run workflow) to test the build without a release.

## The download link

The ZIP file always has the name `DeAgent-macos.zip`. This link always gives the file of the newest published release:

```text
https://github.com/christianheidorn/deagent/releases/latest/download/DeAgent-macos.zip
```

The website uses this link. Do not change the name of the file. A draft and a pre-release do not count as the newest release.

After the first public release:

1. In the README of this repository, replace "There is no finished download yet" with the download link.
2. In the website, set `released` to `true` in `site.config.mjs`. Its tests then show the texts that still need a change.

## Signature and notarization

Without a Developer ID from Apple, macOS blocks a downloaded app. The user must then permit it in System Settings → Privacy & Security. With these secrets in the repository settings, the workflow signs the app and sends it to Apple for notarization:

| Secret | Value |
| --- | --- |
| `APPLE_CERTIFICATE` | The Developer ID Application certificate (`.p12`) as Base64 text |
| `APPLE_CERTIFICATE_PASSWORD` | The password of the `.p12` file |
| `APPLE_SIGNING_IDENTITY` | For example `Developer ID Application: Name (TEAMID)` |
| `APPLE_API_ISSUER`, `APPLE_API_KEY` | The issuer ID and the key ID from App Store Connect |
| `APPLE_API_KEY_P8` | The content of the `.p8` key file |

Nobody has tested this part yet, because the project has no certificate.

## Check a download

```bash
gh attestation verify DeAgent-macos.zip --repo christianheidorn/deagent
```
