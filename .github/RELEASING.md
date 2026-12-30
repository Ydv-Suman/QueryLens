# Terminal releases

Set the version in `querylens-tui/Cargo.toml` to match the desktop release and update the workspace lockfile. Push the matching `vMAJOR.MINOR.PATCH` tag. The Release workflow creates a draft and attaches the desktop installers. In parallel, Terminal downloads builds the CLI for macOS Intel and Apple Silicon, Linux x64 and ARM64, and Windows x64.

Review the draft and downloads before publishing. The release title is the version number. The tables use GitHub asset sizes in decimal MB. Always use a new tag for changed binaries.

## Adding terminal builds to an existing release

Run **Terminal downloads** from the default branch with the existing tag, for example

```sh
gh workflow run terminal.yml --ref main -f tag=v1.1.0
```

The binaries come from that tag, including its original dependencies. The v1.1.0 tag predates the native Windows and Linux credential stores and the `--version` option. Repeating the workflow fills in missing archives and keeps published archives and their checksums intact.

## Package repository

The public repository `Ydv-Suman/homebrew-tap` hosts both `Formula/querylens.rb` and `bucket/querylens.json`. Initialize it with a README before running the package workflow. Set the QueryLens Actions secret `HOMEBREW_TAP_TOKEN` to a fine-grained token with Contents read and write access to that repository only. No credentials belong in the formula or manifest.

**Update Homebrew and Scoop** runs when a stable release is published. For an already published release, run it manually after the terminal archives are available. It always selects the latest published stable version and requires a GitHub SHA-256 digest for every archive.

```sh
gh workflow run tap.yml --ref main
```

Maintainers can also generate both files in an existing local tap checkout without an Actions secret, then review and commit them there.

```sh
python3 scripts/terminal_release.py v1.1.0 --tap ../homebrew-tap
```

Run the packaging tests with `python3 -B -m unittest discover -s scripts`.
