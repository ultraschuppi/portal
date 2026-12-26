# Schattenfang

Shadow tag on a giant sundial, for 1 to 12 players per square, in the browser on a phone or a
PC. Bots fill the square up to six.

A day lasts two minutes. Step on somebody's shadow and you take a third of their light, plus
three. The sun moves on meanwhile:

- **Where you stand matters.** Shadows fall away from the sun, so you can only be caught from
  one side, and that side turns during the day.
- **The time of day matters.** At noon shadows are stubs. In the evening they are many metres
  long, and in the last 25 seconds a catch is worth twice the bonus.
- **Leading is dangerous.** The more light you carry, the longer your shadow.
- **Shade is safe but cold.** Without a shadow nobody catches you, and you catch nobody. After
  seven seconds you are frozen: slow, and losing light. Clouds are shade that moves.
- **Whoever was caught** has no shadow for four seconds, is a little faster and catches nobody.

Move with WASD, the arrow keys, a gamepad or a finger anywhere on the screen; dash with space,
the button or a second finger.

## Build and install

`build.sh` builds for this machine (tools: see the [portal's README](../../README.md)), then

```sh
target/release/schattenfang 127.0.0.1:8795 ./data
```

For a Raspberry Pi with the portal on it, `deploy/package.sh` builds for 32 and 64 bit and
packs both with an installer:

```sh
games/schattenfang/deploy/package.sh
scp target/schattenfang-pi.tar.gz pi@raspberrypi:
ssh -t pi@raspberrypi 'tar xzf schattenfang-pi.tar.gz && sudo sh schattenfang-pi/install.sh'
```

The installer makes the user and service `schattenfang`, adds the game to
`/etc/portal/games.toml` (keeping the old file as `games.toml.before-schattenfang`) and lets the
portal's switch page turn it on and off. The portal is not restarted. Run it again to update.
If port 8795 is taken: `sudo PORT=8801 sh install.sh`.

To remove it: `sudo systemctl disable --now schattenfang`, take its `[[game]]` out of
`games.toml`, and delete `/etc/systemd/system/schattenfang.service`, `/opt/schattenfang` and
`/var/lib/schattenfang` (the best days).

## How it works

- `rules/`: the square, the sun, shade and movement. The server and the browser run the same
  code, so the own player moves at once and the server's answer rarely corrects anything.
- `server/`: decides everything, 30 steps and 15 snapshots a second. Browsers send only
  directions, and never more steps than time has passed. It sleeps while nobody plays.
- `client/`: the rules and the pass as WebAssembly. `web/`: the page, drawn on a canvas, without
  any pictures or sound files.

The player is the [pass](../../docs/pass.md); the game stores no identity of its own. On joining,
the server sends a random number and the browser signs it (`schattenfang join 1 <number>`) with
the root key. The key itself never leaves the browser. The list of best days is
`players.json` in the data folder.
