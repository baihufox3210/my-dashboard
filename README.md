# baihu's site

The source of [baihu-tw.com](https://baihu-tw.com): posts, projects, friends, a guestbook, music, an admin area and a pile of easter eggs. Everything is Rust, from the server and database to the code that runs in the browser, and it builds into a single executable.

The page is painted as the current sky over Xinzhuang, with dawn, day, dusk and night colors that follow the sun, and the real moon phase on the home page. You can set your own wallpaper (one for desktop, one for mobile) in the admin; the site picks colors from it so text stays readable.

## Run it locally

You need [rustup](https://rustup.rs). The toolchain and the wasm target install themselves from `rust-toolchain.toml`. No Node required.

```bash
cp .env.example .env
cargo run
```

Fill in at least `ADMIN_USERNAME` and `ADMIN_PASSWORD` in `.env` first. Then open <http://127.0.0.1:3001>; the admin is at `/login`.

| Command | What it does |
| --- | --- |
| `cargo run` | Start the site |
| `cargo run -- check` | Dry-run startup against a copy of the data |
| `cargo run -- backup [file]` | Back up the database, even while running |
| `cargo run -- import` | Import data from the old Node version (done automatically on first start) |
| `cargo test -p baihu -p baihu-core -p baihu-studio -p baihu-eggs` | Run the tests |

CI also runs `cargo fmt`, `cargo clippy` for the server and the wasm crates, and a weekly `cargo audit`.

## Layout

| Crate | Contents |
| --- | --- |
| `crates/core` | Shared logic with no I/O: Markdown, sky colors, moon and sun, lunar calendar, color picking |
| `crates/server` | The site itself: axum, maud templates, SQLite |
| `crates/site` | Interactivity for public pages: music player, page flipping, search, reactions, comments |
| `crates/studio` | The admin and editor |
| `crates/eggs` | Easter eggs, loaded lazily. See [EASTER_EGGS.md](EASTER_EGGS.md) |
| `crates/dom` | Small browser helpers shared by the wasm crates |

`crates/server/build.rs` compiles the wasm crates and bundles them with styles, fonts and images into the executable.

Pages are fully rendered on the server and work without JavaScript; wasm only makes them smoother. Public content is kept in memory, writes go through a single SQLite connection in WAL mode, and all visitor input is treated as untrusted (strict CSP, rate limits, uploads checked by content and re-encoded).

## Configuration

Set in `.env` or as environment variables (which win).

| Name | Default | Notes |
| --- | --- | --- |
| `ADMIN_USERNAME`, `ADMIN_PASSWORD` | required | Username can't be `admin`; password needs 8+ characters |
| `SITE_URL` | from the request | Public URL, used for previews, RSS and the sitemap |
| `API_HOST`, `PORT` | `127.0.0.1`, `3001` | Where to listen |
| `TRUSTED_PROXY_IP` | localhost only | Proxies trusted to report the visitor IP (addresses or CIDRs, comma-separated) |
| `SITE_START_DATE` | first start | Used to count the site's age |
| `ANALYTICS_EVENT_RETENTION_DAYS` | `90` | How long per-visit records (with IP) are kept, 1 to 365 |
| `DATA_DIR`, `UPLOADS_DIR`, `GEOIP_DIR` | `data`, `public/uploads`, `data/geoip` | Where data lives |
| `GEOIP_DISABLED` | | Set to `1` to skip city lookup |
| `GITHUB_CLIENT_ID`, `GITHUB_CLIENT_SECRET` | | Lets visitors sign in with GitHub to comment. Callback URL is `SITE_URL` + `/guestbook/github/back`. A GitHub App must be public |
| `BAIHU_LOG` | `info` | Log level |

## Data

- `data/baihu.db`: all content, comments and analytics. Backed up daily to `data/backups` (14 kept).
- `public/uploads`: uploaded files. Unused files move to `data/trash` after a week and are deleted 30 days later.
- `data/geoip`: [DB-IP City Lite](https://db-ip.com/db/download/ip-to-city-lite), installed by the update script.

None of these are committed to Git.

## Deploying

After a merge to `main`, GitHub Actions tests and builds the executable. On the server:

```bash
cd /data/projects/my-dashboard
bash deploy/update.sh
```

The script downloads and verifies the build, dry-runs it on a copy of the data, backs up, switches over and checks the key pages. If any step fails, it rolls everything back.

- `bash deploy/update.sh --back` goes back to the previous version.
- `bash deploy/update.sh --restart` only restarts and restores the nginx config.
- `BUILD=1 bash deploy/update.sh` builds on the server instead of downloading.

Use `SERVICE=…` and `CONTAINER=…` if your names differ (`CONTAINER=none` without an nginx container). Logs are in `journalctl -u baihu-blog-api`, and `/healthz` reports the running version.

For a new machine, clone the repo, write `.env`, add a systemd service that runs `bin/baihu serve` from the project directory, start an `nginx:alpine` container, and run `deploy/update.sh`. `deploy/nginx.conf` forwards everything to `API_HOST:PORT`.

## Credits

- [CactusSerif](https://github.com/MoonlitOwen/CactusSerif) for headings, SIL Open Font License 1.1.
- Moon imagery from USGS Astrogeology and the Clementine mission, public domain.
- [IP Geolocation by DB-IP](https://db-ip.com), CC BY 4.0.
- Taiwan district boundaries from the Ministry of the Interior via [taiwan-atlas](https://github.com/dkaoster/taiwan-atlas), MIT.
- xkcd 327 [Exploits of a Mom](https://xkcd.com/327/), CC BY-NC 2.5.
- Padoru art by ManaAlchemist; the character is Nero Claudius from the Fate series.

## License

The code is under the [MIT License](LICENSE). The fonts, images and data listed above keep their own licenses.
