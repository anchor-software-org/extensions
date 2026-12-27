# Anchor extensions

The list of community extensions for [Anchor](https://github.com/anchor-software-org/anchor), and the tool for making your own.

## Install an extension

In Anchor Desktop, open **Extensions**, then **Browse**, click **Turn on community extensions**, then **Install**. This is off by default, and Anchor doesn't contact this list until you turn it on.

To install one that isn't listed, click **Install from folder** and choose the folder with `manifest.json` in it.

Extensions are programs that run with full access to your account. Pull requests here are reviewed, but only install ones you trust.

## Make an extension

You need [Rust](https://rustup.rs).

```sh
git clone https://github.com/anchor-software-org/extensions
cd extensions
cargo ext new my-extension ../my-extension
cargo ext link ../my-extension
```

In Anchor, open **Extensions** and click **Enable**. After changing your code, run `cargo ext link` again and click **Restart**.

The starter is one short Rust file: it prints what to show as JSON, and reads button presses back. The [extension guide](https://github.com/anchor-software-org/anchor/blob/main/docs/developer/extensions.md) lists everything you can show. Other languages work too, as long as `exec` in `manifest.json` runs your program.

When it's ready to share, see [CONTRIBUTING.md](CONTRIBUTING.md).
