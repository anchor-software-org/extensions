# Anchor extensions

Extensions add your own controls and information to [Anchor](https://github.com/anchor-software-org/anchor),
on both your Linux desktop and your phone.

## Available extensions

<!-- catalog:start -->
| Extension | What it does | Version | Needs |
| --- | --- | --- | --- |
| [System Monitor](https://github.com/anchor-software-org/system-monitor) | See your PC's CPU, memory, disk and uptime from your phone. | 0.1.0 | python3 |
<!-- catalog:end -->

## Install one

You need Python 3.11 or newer and git.

```bash
git clone https://github.com/anchor-software-org/extensions.git
cd extensions
./ext install system-monitor
```

Then open **Extensions** in Anchor on your desktop and click **Enable**.

Extensions are programs that run with your user permissions. They are reviewed before they are
listed, but only enable ones you trust.

| Command | What it does |
| --- | --- |
| `./ext list` | Show what's available and what you have installed |
| `git pull && ./ext install <id>` | Update an extension |
| `./ext remove <id>` | Remove one (click **Disable** in Anchor first) |

## Add your own

See [CONTRIBUTING.md](CONTRIBUTING.md). It takes a small script, a manifest, and one pull request.
