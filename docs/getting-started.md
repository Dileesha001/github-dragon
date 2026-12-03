# Getting Started

Three ways to run `github-dragon`: on your GitHub profile README, from the command line,
or as a Rust library.

## On Your Profile README

GitHub displays the `README.md` of the repository named after your username (for example,
`Dileesha001/Dileesha001`) on your profile page. To give it a dragon that updates every
night:

1. Copy [examples/profile-workflow.yml](../examples/profile-workflow.yml) into your
   profile repository as `.github/workflows/dragon.yml`.
2. Embed the dragon in your profile `README.md`:

   ```html
   <img src="dragon/dragon.gif" width="256" alt="My GitHub dragon" />
   ```

   The default GIF exports at `2x` native pixel scale (`512x512`), so `width="256"`
   renders crisp pixel art on high-DPI displays.

3. Trigger the workflow once from the **Actions** tab so your dragon appears right away.

| Input        | Default              | Meaning                                                         |
| ------------ | -------------------- | --------------------------------------------------------------- |
| `login`      | The repository owner | GitHub account whose dragon to draw                             |
| `body`       | `obsidian`           | `obsidian`, `ivory`, `jade`, `crimson`, `gold`, or `frost`      |
| `size`       | `256x256`            | Sky canvas size in native pixels (`WIDTHxHEIGHT`)               |
| `scale`      | `2`                  | Export pixels per native pixel (`1` through `4`)                |
| `output-dir` | `dragon`             | Folder receiving `dragon.gif`, `dragon.png`, and `preview.html` |
| `token`      | `github.token`       | Token for reading public GitHub data                            |

### A Wide Sky Banner

Your dragon can fly across the full width of your profile README:

```yaml
with:
  body: jade
  size: 768x256
  scale: 1
```

```html
<img src="dragon/dragon.gif" width="100%" alt="My GitHub dragon" />
```

In a square sky the dragon circles the center. In a rectangular sky it flies a daily
procedural aerial track—an oval or figure-eight with loop-the-loops and S-weaves—seeded by
your account ID and observation date.

## From the Command Line

Install from source with Cargo and ensure `gh` is authenticated (`gh auth login`):

```sh
cargo install --path . --locked
github-dragon collect octocat --output snapshot.json
github-dragon render snapshot.json --output-dir dragon --body obsidian
```

Open `dragon/preview.html` in a browser to inspect both `dragon.gif` and `dragon.png` on
GitHub Light and Dark backgrounds.

## As a Rust Library

```rust
use github_dragon::behavior::select_behavior;
use github_dragon::coat::DragonBody;
use github_dragon::dragon::derive_dragon_development;
use github_dragon::history::AccountSnapshot;
use github_dragon::motion::frame_count;
use github_dragon::output::{encode_gif, encode_png};
use github_dragon::render::{render_dragon, render_flight_frame};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let snapshot_json = std::fs::read_to_string("snapshot.json")?;
    let account_snapshot: AccountSnapshot = serde_json::from_str(&snapshot_json)?;
    let development = derive_dragon_development(&account_snapshot)?;
    let body = DragonBody::Obsidian;
    let behavior = select_behavior(&development);
    let frames: Vec<_> = (0..frame_count(behavior))
        .map(|frame_index| render_flight_frame(&development, body, behavior, frame_index))
        .collect();
    std::fs::write("dragon.gif", encode_gif(&frames)?)?;
    std::fs::write("dragon.png", encode_png(&render_dragon(&development, body))?)?;
    Ok(())
}
```
