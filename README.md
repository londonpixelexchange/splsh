# splsh

**S**urface **P**hysics **L**ab in your **SH**ell.

![splsh](splsh.png)

Click the water: a ripple tank in the terminal. Clicking the mouse in the terminal drops a raindrop where you clicked. Automatic raindrops optional.

This was built as a way to demonstrate the 24-bit Truecolor capability of [Moth](https://getmoth.dev).  It was written in Python for no good reason (it was called "PyPond") and then ported to Rust, because that seemed fairly sensible.

## Install

With Homebrew, on macOS or Linux:

```sh
brew install londonpixelexchange/tap/splsh
```

Or download a ready-made binary from the
[releases](https://github.com/londonpixelexchange/splsh/releases) and put
`splsh` somewhere on your PATH. There are builds for macOS (Apple silicon
and Intel) and Linux (x86_64, ARM64 and 32-bit ARM; the `musl` builds are
fully static and run on any Linux).

To build it yourself from source, with Rust installed:

```sh
cargo install --path .
```

## Usage

```sh
splsh                          # click to drop, 24-bit colour, half-block cells
splsh --rain drizzle           # none, drip, drizzle, steady or storm
splsh --edges absorb           # reflect (default), absorb or wrap
splsh --palette lava           # ocean, lagoon, ink, lava, dusk or moss
splsh --hue 120                # turn the palette round the colour wheel
splsh --brightness 70          # percent, 20 to 200
splsh --full                   # whole characters, two columns a cell
splsh --full --mini            # whole characters, one column a cell
splsh --steps 4                # 120 wave steps per second (default)
splsh --256                    # for terminals without 24-bit colour
splsh --nocolour               # ASCII (always whole characters)
splsh --fps 30 --damping 0.98
splsh --no-sync                # omit synchronised output markers
splsh --benchmark --fps 60 --duration 30
splsh --pool                   # a pool of light up to the left, darker corners
splsh --pool 0.5               # the same, half as strong (0 to 2)
splsh --vignette               # corners fade to the terminal's background (0 to 10, 1 if left out)
splsh --vignette 6             # a strong vignette: only the middle stays clear
splsh --background "#202830"   # fade to this colour instead of asking the terminal
splsh --pool --vignette 0      # the pool of light without the dark corners
splsh --no-status              # no status text at the bottom
```

Keys in runtime:

| Key     | Does                                                      |
|---------|-----------------------------------------------------------|
| `+` `-` | turn the colours round the colour wheel (15 degrees a press) |
| `[` `]` | darker / brighter (10% a press)                           |
| `(` `)` | less / more vignette                                      |
| `p`     | next palette                                              |
| `r`     | next kind of rain                                         |
| `e`     | next kind of edge                                         |
| `q`     | quit (Ctrl-C works too)                                   |

Edges: reflect holds the water outside the window flat, so waves bounce back upside down; absorb damps the water more and more towards the border, so waves fade out as if the pond went on; wrap sends a wave that leaves one side back in on the opposite side.

The vignette fades the water towards the terminal's own background colour, which splsh asks the terminal for when it starts. Most terminals answer. If yours doesn't, it fades to black (or use `--background`).

## Rendering and timing

Splsh skips unchanged frames and updates changed runs of ANSI cells.
It redraws a whole row when that takes fewer bytes.
Synchronised output is enabled by default to reduce tearing. Try `--no-sync`
if the terminal draws frames slowly. A still pond without rain sleeps between input and
resize events, with a size check once a second.

The default is `--steps 4` in every display mode. That gives 120 wave steps
per second. Use `--steps 2` for 60 Hz or `--steps 1` for 30 Hz.
`--fps` sets the rendering limit independently. Late frames are skipped.
After a long stall, catch-up is limited to 250 ms or 1024 steps per batch.

### Measuring throughput

Run the benchmark at a fixed window size to compare settings.

```sh
splsh --palette lagoon --pool --vignette 2 --no-status --benchmark --fps 30 --duration 15
```

Benchmark mode adds a repeatable drop every half second, starting in the
centre. After the run, splsh reports simulation, encoding and write times,
bytes per written frame, skipped render deadlines and percentiles of the
intervals between completed writes. Generated frames include unchanged
frames that needed no output. A completed write means the terminal stream
accepted the data. Measuring displayed frames requires observing the
terminal itself.

## The wave rule

```
new = damping * ((L + R + U + D) / 2 - old)
```

## Needs

A terminal that reports the mouse (Moth, xterm, iTerm2, kitty, GNOME Terminal, etc, tmux with `set -g mouse on`, ...) on macOS, Linux or another Unix.

## Licence

MIT. See [LICENSE](LICENSE).
