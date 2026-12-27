# Add an extension

An extension is a script that prints JSON. Anchor draws it on the desktop and phone. The
[extension guide](https://github.com/anchor-software-org/anchor/blob/main/docs/developer/extensions.md)
lists every control you can use.

## 1. Build it

Fork and clone this repository, then create your extension in its own folder outside it:

```bash
./ext new my-extension ../my-extension
```

Fill in `manifest.json` and add a `LICENSE` file. To try it in Anchor:

```bash
./ext check ../my-extension
./ext link ../my-extension
```

Open **Extensions** in Anchor, click **Rescan**, then **Enable**. After you change the code, click
**Restart**.

## 2. Publish it

Push your extension to its own public git repository, then list it from your fork:

```bash
git switch -c add-my-extension
./ext add my-extension https://github.com/you/my-extension
git add -A
git commit -m "Add my-extension"
```

Use `--path <folder>` if the extension isn't at the top of its repository. Push the branch and open
a pull request with one extension in it.

## 3. Review

Automatic checks run first, then a maintainer reads the code. Once the pull request is merged, the
extension appears in the README and anyone can install it.

## Update it

Raise `version` in your extension's `manifest.json` and push it. Then, in your fork:

```bash
git switch -c update-my-extension
./ext update my-extension
git commit -am "Update my-extension"
```

Open a pull request. A listed version can't change without a higher version number.

## Requirements

- The id uses lowercase letters, digits and hyphens, and isn't taken.
- Ship readable source, not compiled programs. Files total 5 MiB or less.
- List every program it needs in `requires`, including `python3`.
- Don't collect data, or download and run other code, without clearly telling the user.
