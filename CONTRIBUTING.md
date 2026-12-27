# Publish an extension

Your extension lives in your own GitHub repository. This one only holds the list, `extensions.json`.

## Add it

1. Fill in `manifest.json`, add a `LICENSE` file, and check it with `cargo ext check ../my-extension`.
2. Push it to a public GitHub repository.
3. Push a tag that matches the version, such as `0.1.0`. The starter's workflow builds the packages and creates the release.
4. In your fork of this repository, run `cargo ext add you/my-extension`, commit `extensions.json`, and open a pull request.

Once it's merged, everyone with community extensions turned on can install it.

## Update it

Raise the version in `manifest.json`, push the matching tag, then run `cargo ext update my-extension` and open a pull request. The list pins the version and checksum, so nobody gets an update before it's reviewed.

## Script extensions

An extension without a `Cargo.toml` is packaged as it is, for every CPU. List the programs it needs, such as `python3`, under `requires`. Copy [the release workflow](template/.github/workflows/release.yml) into your repository.

## What reviewers check

- It does what its description says, and nothing hidden.
- It doesn't collect data or contact servers without saying so.
- The release was built from the public source.
