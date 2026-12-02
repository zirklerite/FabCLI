# FabCLI v0.2.2

Command-line tool for the Epic Games Store and Fab marketplace, designed for AI coding agents (Claude Code, Cursor, Codex CLI, Gemini CLI, Aider) and usable by humans directly.

## Supported platforms

- Windows x64 — fabcli-v0.2.2-windows64.zip
- Linux x64 (Ubuntu 24.04 LTS) — fabcli-v0.2.2-linux64.tar.gz (runtime deps: libgtk-3-0t64 libwebkit2gtk-4.1-0 libsoup-3.0-0)

## Upgrading

From v0.2.0 or v0.2.1: `fabcli update`. Then `fabcli skill update` to get the matching Claude Code skill.

From v0.1.0: install this release by hand once, since v0.1.0's `fabcli update` can't read the current archive layout. `fabcli update` works from then on.

New install: unpack the archive and run `install.bat` (Windows) or `./install.sh` (Linux) from the unpacked folder.

## Claim this month's free assets in one command

`fabcli claim-promo-batch` with no UIDs claims every current Limited Time Free ("Free for the Month") asset:

- It finds the current promos itself, across every page of results.
- It claims each one through Fab's checkout, at a total of exactly 0.
- Assets you already own answer `already_owned`.

Safety:

- The whole search finishes before anything goes into your cart. If any page fails, nothing is claimed.
- If no promo is running, the result is empty, with exit 0.
- An order is still placed only when Epic's checkout reports a total of exactly 0. Paid purchases remain impossible.

To claim only some of the promos, pass the UIDs you chose with `--uids a,b`, as before.

## `search` can follow the result pages

A plain `fabcli search` returns one page, and Fab caps a page at 24 rows: a `--count` above 24 is ignored. Fab sends no total, so the only way to get everything is to follow the pages.

`fabcli search --limit <N>` follows them for you, up to N rows (1 to 10,000), and prints a single merged result.

- The output adds `meta: {count, truncated, pages}`. `truncated: true` means more rows existed than N.
- Each listing appears once, and `--with-ownership` marks every row.
- If a page fails, the command fails and prints nothing, rather than a partial list.
- Without `--limit`, `search` behaves exactly as before.

**If you pipe `search` into a batch command, add `--limit`.** Without it, the batch only sees the first 24 results. Example:

`fabcli search --filter is_free=1 --limit 500 | fabcli claim-batch --from-stdin-json`

The README, the Claude Code skill, `fabcli guide` and the playbooks now use `--limit` in every pipeline. The `claim-free-batch` playbook's old `--count 500` only ever fetched 24 rows.

## Fixed: promo claims on Linux with a `C.UTF-8` locale

On Linux, when the locale was `C.UTF-8` (the default in WSL, containers and SSH sessions), Epic's checkout page in `claim-promo` stayed blank. Every promo then failed with `non_zero_total` and `total: null`. No order was placed. The checkout window now uses the language `en-US` when the locale is C-like, and the claim goes through. Other locales, such as `en_US.UTF-8`, are unchanged.

## Verification

SHA256SUMS.txt ships alongside the archives. `fabcli update` verifies the archive's SHA-256 against it automatically.

## Disclaimer

Unofficial third-party tool — not affiliated with Epic Games or Fab. Upstream APIs are undocumented and may change without notice. Driving them may breach Epic's/Fab's ToS and put your account at risk. Use modestly, prefer the cache over parallel fan-out, and don't share an account between automation drivers. Provided as-is under GPL-3.0-or-later with no warranty.
