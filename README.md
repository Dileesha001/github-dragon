# GitHub Dragon

`github-dragon` draws a pixel-art dragon from a GitHub account's public activity. Its
languages color its scales, its contributions grow it from hatchling to elder dragon, its
streaks ignite its wings and dorsal crest, and the day that just ended decides how it
flies. A nightly workflow puts the dragon on a profile README as a looping GIF, the same
tool runs from the command line, and the Rust library underneath is deterministic and
zero-I/O after collection.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/bodies-dark.png" />
  <img src="docs/bodies-light.png" alt="The six dragon bodies — obsidian, ivory, jade, crimson, gold, and frost — across six growth stages" />
</picture>

## Repository Structure

```text
.
├── .github/      workflows and Dependabot
├── docs/         the getting-started guide and the dragon render sheets
├── examples/     the profile workflow and the dragon library generator
├── src/          the library and the github-dragon command
├── tests/        the public-boundary tests and their fixtures
└── action.yml    the GitHub Action
```

## Dragon Traits & Activity Behaviors

- **Scale Pigments**: Repository primary languages map by hue into five dragon scale pigments (ruby red, shadow black, amber yellow, ember orange, sapphire blue), blended over organic scale patches and chevron armor nets.
- **Growth (`0` to `100,000` contributions)**: Grows continuously from a compact big-eyed hatchling with horn nubs into a grand winged serpentine elder dragon with swept horns, flowing barbels, four clawed limbs, and a diamond spear-spade tail.
- **Six Bodies (`--body`)**: `obsidian` (default), `ivory`, `jade`, `crimson`, `gold`, or `frost`. Every body remaps clashing pigments so every language stays vivid on both GitHub Light and Dark themes.
- **Streak Marks**: Current weekly streaks ignite wing rims, tips, and dorsal crest spikes with molten flame; record streaks raise scale vibrancy and add celestial scale glints.
- **Five Daily Animations (15 FPS seamless loops)**:
  - **Soar**: Everyday majestic wingbeat-and-glide circuit around the sky (or daily procedural oval, figure-eight, loop-the-loop, and S-weave track in wide banners).
  - **Skyrush**: Two fast burst-and-glide laps with trailing ember sparks when crossing a contribution milestone (`1k`, `5k`, `10k`, `25k`, `50k`, `100k`) or finishing a top-10% Sunday.
  - **Fire breath**: Hovering fire-jet breath on the first contribution day of an ISO week.
  - **Roost**: Calm mist-veiled hovering with curling snout smoke after `14+` quiet days.
  - **Slumber**: Deep twilight-mist slumber with a slow wing twitch after `60+` quiet days.

## Usage

### Requirements

- **Profile README**: A GitHub account. The Action runs in your `<username>/<username>` profile repository workflow using its built-in `GITHUB_TOKEN`.
- **Command line**: Rust at or above `rust-version` in [Cargo.toml](Cargo.toml), plus an authenticated [GitHub CLI (`gh`)](https://cli.github.com).
- **Library**: Rust at or above `rust-version` in [Cargo.toml](Cargo.toml).

See [docs/getting-started.md](docs/getting-started.md) for profile workflow setup, wide banner tracks, CLI flags, and Rust library usage.

## Attribution & License

MIT. See [LICENSE](LICENSE). Inspired by and derived from [`git-koi`](https://github.com/yalongwastaken/git-koi) by Anthony Yalong.
