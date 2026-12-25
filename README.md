# Strata

Strata keeps a private timeline of what you do on your computer and shows it on your phone or in a browser.

On a Mac it looks at the screen while you work. On a Mac or Linux it can also read your conversations with coding agents (Codex, Claude Code and T3 Code). It turns both into short entries, gathers the ones that belong to the same piece of work, and sends them to a small Android app.

On a Mac, an icon in the menu bar has a red dot while the screen is being recorded. Click it to pause or resume.

## What leaves your computer

- Screenshots and conversation text go to ChatGPT, with your own subscription, to be summarized. So do the finished entries, to be gathered into pieces of work. Passwords and keys that Strata recognizes are taken out of text first.
- Finished entries go to the phones you pair, encrypted from end to end and directly, without a server.
- To find each other when they are not on the same network, the computer and the phone leave their internet addresses in the public address book that BitTorrent uses. The note is encrypted, only the two of them know where it is and can read it, and it disappears after about two hours. Others in that address book see that some computer at your internet address uses it, not what for.

There are no accounts and no cloud storage. Screenshots are never written to disk and are gone within 10 minutes. The timeline is one file on your computer: `~/.strata/strata.db`. Strata also writes what it learned as Markdown in `~/.strata/memories`, for your coding agents to read.

## Install

You need a ChatGPT subscription and [Rust](https://rustup.rs).

```sh
cargo build --release
./target/release/strata setup
```

Setup signs you in, asks what to read, starts Strata at login and shows a code for your phone. On a Mac it also opens the page in System Settings where you allow screen recording.

The phone's app also opens as a window on the computer itself. To have it, build it before the setup:

```sh
cargo build --release --manifest-path phone/Cargo.toml --target-dir target
```

On a Mac, setup puts it into Strata: open it from the icon in the menu bar, or open Strata like any other app. On Linux, run `target/release/strata-phone`.

`strata status` shows how it is doing. `strata help` lists the other commands.

## Other apps

Strata can also read meetings, messages and mail from your apps, through [Executor](https://executor.sh). Do this on one computer only:

```sh
strata connect https://executor.sh/mcp
```

It opens the sign-in. Allow only tools that read. From then on Strata finds the apps by itself, learns how to read each one, and keeps what it read in `~/.strata/sources`. `strata disconnect` ends it.

## Phone

The app runs on Android 13 or newer. Install it from the server that builds it, `https://<your server>/updates/strata.apk`, then scan the code that `strata setup` or `strata pair` shows. After that, the app offers each new version by itself, and is updated before you go on. The button at the top right opens a field for your own words: how Strata should write, and what it should know about you.

The phone reaches your computer at home and on the go. A few mobile networks don't let two devices find each other at all. There, new entries arrive when the phone is back on Wi-Fi, or you add a relay.

The window on a Mac or a Linux computer shows that computer by itself. It can show others too: run `strata pair` on the other computer, then scan its code with the Mac's camera or paste the address it prints.

Strata also runs in a browser, which needs a server with a relay. `strata pair` then shows an address for it: open that, scan the code with the browser's camera, or paste the address, and the browser is paired like a phone. It keeps the timeline in its own storage, so other people who use the same browser can read it.

## Server

Your computers and phones don't need a server to reach each other. One is useful for three things: it builds the phone app and its updates, it holds the app for browsers, and it runs a relay for networks where a direct connection is not possible. The relay passes on what it cannot read. Any Debian or Ubuntu machine with a public web address works, such as `strata.example.com`.

```sh
server/setup <your server>
```

It needs git, jq, clang, zstd, a Java 21 development kit, an Android SDK in `~/Android/Sdk` with NDK 27.1.12297006, the Kotlin compiler in `~/strata/tools/kotlin`, and Rust 1.100.1 with the targets `aarch64-linux-android` and `wasm32-unknown-unknown`. Every two minutes it checks this repository, and when the app has changed it builds, signs and offers the new version, and puts the same app for browsers at `https://<your server>/app/`. Lines that start with `- ` in the messages of commits to `phone` are what the app shows as new.

To use the relay, put its address and the word in `~/strata/token` into `~/.strata/config.json` as `relay` and `relay_token`. Keep a copy of `~/strata/signing`: phones only accept updates signed with that key.

## Folders

- `src`: the program for Mac and Linux
- `phone`: the app for Android and browsers, built on [Rune](https://github.com/anomalyco/rune)
- `server`: the relay, the phone app's updates and the app for browsers
