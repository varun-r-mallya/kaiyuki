# kaiyuki

Tiny dancing characters that live on your Linux desktop.

One small binary with the animations built in. ~2.5 MB RAM and well under 1% CPU per character.

## Install

```sh
curl -L -o ~/.local/bin/kaiyuki https://github.com/varun-r-mallya/kaiyuki/releases/latest/download/kaiyuki-x86_64-linux
chmod +x ~/.local/bin/kaiyuki
ln -sf kaiyuki ~/.local/bin/uishig   # second character
```

Requires x86_64 Linux with X11 or XWayland and glibc 2.39+.

## Usage

```sh
kaiyuki          # start dancing
kaiyuki stop     # stop
uishig           # the other character
uishig stop
```

- Left-drag to move, right-click to dismiss.
- Characters sit on the desktop, below your windows.

## Build

```sh
cargo build --release
```
