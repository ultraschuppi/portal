# The pass: one player for every game

Games behind one portal live at one web address, so their pages share one `localStorage`.
The pass uses that: the player's identity is stored there once, and every game that knows the
pass uses it instead of an identity of its own. The player has the same id, the same crest
and the same rescue words everywhere, and needs no account, no password and no server that
knows them.

This page is for people who write a game and want it to take part.

## The identity

The scheme comes from open-world-game. A game has to compute exactly the same values, or its
players will not be recognised elsewhere.

| Thing | Definition |
|---|---|
| Root key | An Ed25519 secret key: 32 random bytes (the seed). It *is* the player. |
| Player id | The first 128 bits of `BLAKE3(public key)`, read as a big-endian number; written as 32 hex digits. |
| Crest | A picture computed from the id: outline `id[0] % 16`, colour pair `id[1] % 32`, symbol `id[2] % 32` (bytes of the big-endian id). The drawing is `pass/src/crest.rs`. |
| Rescue words | The root key as 24 words: the 32 key bytes followed by one checksum byte (`BLAKE3(key)[0]`), cut into 24 groups of 11 bits, most significant bit first; each group is an index into the 2048-word list `pass/words.txt`. |
| Rescue QR text | `OWG-RETTUNG:` followed by the same 33 bytes as upper-case hex. |

The word list is German (4 to 8 letters, no umlauts, no two words with the same first four
letters); it is part of the format and the same in every language. When reading words, accept
upper case, umlauts typed as such, commas and line breaks, ignore numbers, and let the first
four letters of a word stand for it.

How a game proves to its server that a player holds the key (device keys, signed identity
cards, join challenges) is the game's own business and not part of the pass. A game may sign
with the root key directly or, like open-world-game, let the root key sign a card that lists
per-device keys.

### Test vector

For the root key `07` repeated 32 times:

- player id `0871f3aabc26e4582c508af5c03884e6`
- rescue words `anker fabrik samba backen klauen lerche brett trio anker fabrik samba backen
  klauen lerche brett trio anker fabrik samba backen klauen lerche brett zitrone`

### Reference code

The crate `pass/` in this repository is the reference: `player_id`, `rescue::rescue_words`,
`rescue::secret_from_words`, `rescue::rescue_qr_text`, `rescue::secret_from_qr`,
`crest::Crest::of` and `crest::crest_pixels` (RGBA pixels of a crest). The identity needs only
`ed25519-dalek` and `blake3` (the crate also pulls in `qrcode`, for the pass page's hand-over
code) and builds for the browser (`wasm32-unknown-unknown`); a Rust game can use it as a
library, any other game can port the few functions and check them against the test vector.

## The two storage entries

| Key | Value |
|---|---|
| `pass.root` | The root key as 64 lower-case hex digits. |
| `pass.name` | The player's name. Missing while it is unknown: a rescue card carries no name. |

Names are cleaned the same way everywhere (`pass_name` in `pass/src/lib.rs`): whitespace
trimmed and collapsed, control characters removed, at most 16 characters, and an empty name
becomes `Player`.

## What a game does

1. **At start, take the pass.** If `pass.root` holds a valid key and it is not the root key
   of the identity the game has stored (or the game has none stored), use it: the same thing
   the game does when a player types in a rescue card. Use `pass.name` as the name. If
   `pass.name` is missing, keep the name the game or its server knows for this player and
   write it to `pass.name`.
2. **A new player makes the pass.** When the game creates a brand-new player and there is no
   `pass.root`, write both entries.
3. **Never replace the pass.** Apart from rule 2 a game does not write `pass.root`. Which of
   several existing players becomes the pass is the player's decision, taken on the portal's
   pass page.
4. **The name follows.** While the pass is the game's player: write `pass.name` when the
   player is renamed in the game, and at start rename the game's player when `pass.name`
   differs.
5. **Keep the player's other devices.** One pass on a phone and on a PC is one player on two
   devices. If the game's server knows devices (identity cards that list them), taking the
   pass must add this device to the player's newest card, not issue a card with this device
   alone: otherwise each device throws the other one out. A device that holds the root key
   may always issue such a card.
6. **Keep what the pass replaces.** If taking the pass replaces a player the game had stored,
   keep the old one where the player can still get its rescue words.
7. **Without a pass nothing changes.** A game served on its own, without a portal, finds no
   entries and behaves as before. A browser that holds only a device key and no root key
   leaves the pass alone.

A game should keep showing the player's rescue words: the pass page and the game show the
same words, and a player may meet the game first. A link to `/pass/` next to them is welcome.
*Entering* a rescue card in the game is different once there is a pass: by rule 1 the pass
would replace that player again at the next start. So while `pass.root` is set, hide that
input or send the player to the pass page, where taking a card changes the pass itself.

```js
// Rule 1 and 2, in the game's start-up code.
const root = localStorage.getItem('pass.root');
if (root && /^[0-9a-f]{64}$/.test(root) && root !== mine?.rootHex) {
  mine = identityFromRootKey(root, localStorage.getItem('pass.name') ?? mine?.name);
  save(mine);
}
if (!mine) {
  mine = newIdentity(askName());
  save(mine);
  if (!root) {
    localStorage.setItem('pass.root', mine.rootHex);
    localStorage.setItem('pass.name', mine.name);
  }
}
```

## What the pass page does

`/pass/` on the portal shows the pass (crest, name, id, rescue words on request), makes a new
one, takes one from 24 words or a QR text, renames it and removes it from the device, and it
carries the pass to another device (next section). It also lists the other players found in
this browser, so the player can make one of them the pass instead of starting over: the
players games stored before they knew the pass, and the ones a game kept under rule 6. The
page only reads and writes the browser's storage. It sends nothing but the messages of the
hand-over described below: public keys, the encrypted pass, and `no` when the player declines.
To another portal the encrypted pass travels in a link, not through a server.

To have your game's players listed there, add its storage format to `stored()` in
`web/pass-page.js`: the entry that holds the game's current player and, for rule 6, the one
that holds the players it replaced. So far it reads Breachline (`breachline.root`,
`breachline.name`, `breachline.earlier`), Floe Rumble (`floe-rumble.identity`,
`floe-rumble.identity.earlier`) and open-world-game (keys ending in `identity.toml`, and `identity.earlier` next to them).

## From one device to another

The rescue words always work. The page also hands the pass over without typing; games have
nothing to do for it, the pass simply appears in `pass.root` on the other device.

Either device can show the code; the other one scans it.

**The device with the pass shows it** (the usual case: pass on the computer, new phone):

1. The device with the pass makes a fresh ECDH P-256 key pair and shows a link as QR code,
   `/pass/#take=<id>.<hash>`: `<id>` is a random channel id (32 hex digits), `<hash>` the
   SHA-256 of its raw public key (base64url).
2. The new device opens the link and asks, always: it says that this device becomes the player
   of the other one, so only do it when holding both, and offers "Take this pass", or "Replace
   my pass" if it already has one. Until the player presses that, it sends nothing and the code
   stays unused: anybody can send such a link. Then it leaves its own fresh public key with
   `PUT /pass/hand/<id>`.
3. The device with the pass fetches that key and only then leaves its own public key, in the
   channel `key`; the new device checks it against `<hash>`. (The channels `key` and `pass` are
   the first 16 bytes, as hex, of SHA-256 of `<id> key` and `<id> pass`.)
4. Both show six digits, made as below from the two raw public keys (that of the device with
   the pass first, then the other). The player compares them and confirms on the device with
   the pass.
5. That device encrypts `{"root": …, "name": …}`, with the name as it is at that moment, and
   leaves `12-byte nonce ‖ ciphertext` in the channel `pass`. The key is derived as below, but
   with the info `portal pass hand-over 1 take`. If the player declines, or its pass is no
   longer the one the code was made for, it leaves `no` instead.
6. The new device checks what it got (a valid root key, and a name that is a string) and that
   its own pass is still the one the player agreed to replace, or that there still is none.
   Otherwise it stores nothing and says so.

The code itself holds no secret of the pass. Someone who photographs it can try to be the new
device, but then the digits differ: they have to send their key before they learn the other
one, so they cannot search for a key that gives the same digits. Comparing the digits is what
protects the pass here. It arrives in the browser the camera opens; to have it in another
one, open the copied link there; the code still works as long as nobody pressed the button in
the first.

**The device without a pass shows it:**

1. The device without a pass shows a QR code. It is a link to the pass page,
   `/pass/#give=<id>.<key>`: `<id>` is a random channel id (32 hex digits), `<key>` a fresh
   ECDH P-256 public key of that browser (raw, base64url).
2. The device with the pass opens the link (its camera does), shows whose pass it would give,
   and asks. Both devices show the same six digits, made as below from that raw public key.
3. On yes it makes a key pair of its own, derives an AES-256-GCM key (ECDH, then HKDF-SHA-256
   with the channel id as salt and the info `portal pass hand-over 1`), encrypts
   `{"root": …, "name": …}` and leaves `its public key ‖ 12-byte nonce ‖ ciphertext` with
   `PUT /pass/hand/<id>`.
4. The first device asks `GET /pass/hand/<id>` every two seconds, decrypts and stores the pass.

In both ways:

- The six digits are the first 3 bytes of the SHA-256, read as a big-endian number, modulo
  1,000,000, padded with zeros to six digits (shown as `012 345`).
- A message body is the bytes named above as base64url without padding; `no` is sent as it is.
- Public keys are raw (uncompressed, 65 bytes), and the salt is the channel id `<id>` as its
  32 hex digits in ASCII, not as bytes.

The portal keeps a message in memory for five minutes and gives it out once. In this second way it sees the
channel id and the ciphertext; the receiving key travels in the link's fragment, which browsers
do not send, so the portal cannot read the pass. Someone who photographs the code can at most
put a pass of their own on your new device; they get nothing from yours. The link has to open
in the browser that holds the pass: a phone whose camera opens another browser shows "no pass
on this device".

## From one portal to another

The identity is the same at every portal, but the browser keeps storage per address, so a pass
made at one portal is not visible at the next. The page can fetch it, once per browser and
portal, without the rescue words. Both portals need a version that knows this, the pass has to
be in the same browser, and the other portal has to be reachable. Games have nothing to do.

1. The player types the other portal's address on the pass page of the portal that lacks the
   pass. If there already is a pass (a game may have made one, rule 2), the page asks before
   going on. It makes a fresh ECDH P-256 key pair, keeps the private key in the tab's
   `sessionStorage` (`pass.asked`) and opens `<other portal>/pass/#ask=<id>.<key>.<address>`:
   `<id>` is 32 random hex digits, `<key>` the raw public key, `<address>` its own origin
   (UTF-8), the last two as base64url.
2. The other portal shows the pass and that address and asks. The address must be an `https`
   origin (or `http` on `localhost` or `127.0.0.1`).
3. On yes it encrypts `{"root": …, "name": …}` as above, with a key pair of its own, `<id>` as
   salt and the info `portal pass hand-over 1 portal`, and sends the browser to
   `<address>/pass/#got=<id>.<its public key ‖ 12-byte nonce ‖ ciphertext>`.
4. The first portal takes the answer once, within ten minutes, only if this tab asked for that
   `<id>` and only if its own pass is still the one the player agreed to replace.

Everything travels in the link's fragment, so neither server sees it. The pass goes only to
the address named in the question, and an answer nobody asked for is dropped.

What games keep on their servers (scores, progress) does not move with the pass.

## What to know about security

- Every page at the portal's address can read `pass.root`. A game behind the portal has to be
  as trusted as the others: a script injected into one game's page could take the players'
  keys. Do not put a game you do not trust behind the same address.
- The rescue words are the key. Whoever has them is that player, on every game.
- The pass lives in one browser on one device. For another device the player brings it over
  once, on the pass page, by QR code or by the rescue words, instead of once per game.
- Giving the pass to a device makes whoever holds that device the player. The pass page asks
  before it gives and before it takes, and shows the same six digits on both devices.
- Giving the pass to another portal trusts whoever runs it with the root key: its pages can
  read `pass.root`. Only do it for portals you trust as much as your own.
- Moving a game to another address (another port counts) leaves the pass behind, because the
  browser keeps storage per address. The player fetches it from the old portal (above) while
  that still runs, or uses the rescue words.
