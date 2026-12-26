# portal

One public port, many games.

A small server for people who run a few self-made browser games on one machine at home, for
example a Raspberry Pi behind [Tailscale Funnel](https://tailscale.com/kb/1223/funnel), which
gives a machine three public ports and no more. The portal sits behind one of them and gives
you:

- **A front page** with a card for every game.
- **A reverse proxy by path:** `https://your-host:8443/shooter/…` goes to the game listed
  under `shooter`, with the prefix removed, WebSockets included. A new game is one more entry
  in a config file, which is read again whenever it changes.
- **A switch page** (`/admin/`) to turn the games' systemd services on and off from a phone.
- **A pass** (`/pass/`): one player identity for all games, kept in the browser, with a crest
  and 24 rescue words; a QR code carries it from one device to the next. See
  [docs/pass.md](docs/pass.md) for how a game takes part.

Pages are in English; a browser set to German gets German. It is one static binary of about
1 MB with no database.

## Build

Rust, plus for the pass page's WebAssembly the target `wasm32-unknown-unknown` and
`wasm-bindgen-cli` in the version pinned in `pass/Cargo.toml`.

```sh
rustup target add wasm32-unknown-unknown
cargo install wasm-bindgen-cli --version 0.2.130
./build.sh                                            # for this machine
./build.sh --target armv7-unknown-linux-musleabihf    # for a Pi, with cargo-zigbuild
cargo test --workspace
```

Plain `cargo build` works only after `build.sh` has run once: the portal embeds `web/pkg`.
The tests of the whole workspace also need `games/schattenfang/build.sh` once.

## Install

On the machine that runs the games (Linux with systemd):

```sh
sudo sh deploy/install.sh ./portal games.toml
sudo tailscale funnel --bg --https=8443 http://127.0.0.1:8790
```

`install.sh` creates the user `portal`, installs the binary to `/opt/portal`, the config to
`/etc/portal/games.toml` (only if there is none yet) and the service `portal`. Run it again
to update the binary. The portal listens on `127.0.0.1:8790` and expects something in front
of it that does HTTPS.

## Games

`games.example.toml` shows every option. In short:

```toml
title = "Games"
title_de = "Spiele"

[[game]]
name = "Shooter"
en = "Two teams, one objective."
de = "Zwei Teams, ein Ziel."
path = "shooter"                # served below /shooter/
backend = "127.0.0.1:8780"      # where the game listens
service = "shooter"             # its systemd unit, for the switch page
```

A game behind the portal has to build its addresses relative to its page (`pkg/client.js`,
not `/pkg/client.js`; the WebSocket from `location`, including the path), because it does not
live at `/`. For a game that cannot do that yet there is `fallback = true`: whatever no other
game claims goes to it. A game on another address can be listed with `url` alone.

The game sees the request without the prefix; the prefix is in the header
`X-Forwarded-Prefix`.

## The switch page

`/admin/` lists the games that name a `service`. Off is `systemctl disable --now`, on is
`systemctl enable --now`, so a game that was switched off stays off after a reboot. The page
also shows how many players are connected through the portal.

It is reachable from the internet, so it has a password. Set it on the server:

```sh
sudo -u portal /opt/portal/portal set-password
```

The portal itself has no rights. `install.sh` writes `/etc/sudoers.d/portal`, which allows
its user exactly those two `systemctl` commands for the units named in `games.toml`; run
`install.sh` again after adding a `service` there.

## Things to know

- All games and the portal's own pages share one web address, and with it cookies and
  browser storage. The pass is built on that, and it also means a game behind the portal has
  to be as trusted as the others: a script injected into one game's page could read the
  players' keys or use a signed-in switch page. Do not put a game you do not trust behind the
  same address, and keep anything with a real sign-in on another one.
- Restarting the portal closes the players' WebSockets.
- The proxy speaks HTTP/1.1 to the games and carries one request per connection.

## A game to start with

[games/schattenfang](games/schattenfang/README.md) is a whole multiplayer game made for the
portal: shadow tag on a giant sundial. It takes its players from the pass and comes with an
installer that adds it to the portal's list. It is also an example of how a Rust game uses the
`pass` crate, in the browser and on its server.

## Contributing

Issues and pull requests are welcome. A pull request should build with `./build.sh` and pass
`cargo test --workspace`. If you change how the pass works, change `docs/pass.md` with it:
games rely on that page.

Found a security problem? Please report it privately through the repository's
"Report a vulnerability" button instead of a public issue.

## Licence

MIT, see [LICENSE](LICENSE). The rescue-card word list `pass/words.txt` is CC0. `pass/src/crest.rs`
and `pass/src/rescue.rs` come from the author's games open-world-game and Floe Rumble.
