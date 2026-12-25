# The phone and the laptop: when a session does not get through

An owner command whose owner is a phone (`permission add`, `rotate`,
`guardian`, `owner …`) opens a one-shot web server on the laptop's local
network address and prints a QR code. The owner app scans it, fetches the
request from that server, shows its review, and posts the signature back
([`MOBILE_OWNER_DESIGN.md`](MOBILE_OWNER_DESIGN.md) §3). Two things must
work: the code must scan, and the phone must be able to open a connection
to the laptop. This page is what to check when one of them does not.

`[V]` is verified with the source given, `[I]` is inferred. Dates are UTC.

## Check first

```sh
scripts/phone-reach.sh            # any phone: open the address it prints in the phone's browser
scripts/phone-reach.sh --adb      # an Android phone on USB with debugging on: checked from the phone itself
scripts/phone-reach.sh --listen <address>   # test another address than the one it picks
scripts/phone-reach.sh --self-test          # the script's own check, on the laptop alone
```

It prints the laptop's address on the local network and the `--listen`
value for owner commands, warns when a VPN routes all traffic through its
tunnel, refuses an address the phone would refuse, wakes a sleeping
Android phone and says which way a block runs (`--adb`), serves one page on a
random port for two minutes, and says whether the phone came: `OK`, or
`BLOCKED` with what to look at. It opens nothing else and sends nothing
anywhere. Run it before an owner command when the phone, the network or
the VPN has changed: a command otherwise waits its whole timeout
(`--phone-timeout`, 120 seconds unless set) for a phone that cannot come.

## The code does not scan

- **Run the command in a terminal window of its own.** [V 2026-11-28] An
  output pane that is not a terminal (an editor's, or an agent's tool
  output) did not show a usable code; the same command run in a terminal
  window did.
- **The code is drawn for a dark background.** Its light squares are the
  block characters and its dark squares are spaces [V `render_qr` in
  `signer/crates/agent-signer/src/phone.rs`]. On a light background it
  comes out inverted, which many scanners do not read [I]. On a light
  background add `--qr-light` to the owner command, or set
  `TPMSIGN_QR_LIGHT=1` once: the code is then drawn with its dark squares
  as the blocks [V `render_qr`, the test
  `the_light_qr_is_the_dark_one_inverted`]; the CLI says so under each code
  it draws for a dark background. Or use a dark profile (in macOS
  Terminal, Settings → Profiles). [V 2026-11-28] In one
  terminal app's window the code looked broken, rows seemingly missing; in
  another it scanned.
- **The rows must touch.** A line spacing above 1, a font that is not
  monospaced, or a window narrower than the code (about 57 columns) breaks
  it into rows with gaps [I].
- **Scan with the owner app**, its "Scan the laptop's QR" button, not the
  camera app.
- **The address printed under the code cannot replace it.** It leaves out
  the session's secret, which travels in the code only, so that a terminal
  log or a pasted transcript does not carry it [V `phone.rs`].

## The phone scanned, and the laptop waits

The CLI prints `waiting up to …s for the phone…` and ends with `no answer
from the phone within …s: check that the phone reaches this computer at
<address>`; the Android app shows a dialog that the request did not get
through. The phone cannot open a connection to the laptop. An address the
phone would refuse outright (one that is not private or link-local, as a
VPN's tunnel can be) is refused by the CLI before it draws the code, with
the `--listen` to give instead [V `session_host_refusal` in `phone.rs`].
An unspecified `--listen` (`0.0.0.0`, `::`, or the IPv4-mapped
`::ffff:0.0.0.0`) is refused before the code
is drawn: it would open the session on every interface of the computer, a
public one included, while the code names one address (#303)
[V `the_pairing_listener_never_binds_every_interface`].

- **The phone awake, and unlocked: for the check, not for a session.** In
  a session the phone connects only after the owner has unlocked it and
  scanned the code with the owner app in front, so a phone locked when the
  code appears is no obstacle: the owner picks it up, unlocks it, scans
  [V 2026-11-28: sessions went through with the phone woken and unlocked
  only after the code appeared]. From 0.4.9 (#271) the apps try the fetch
  again when it does not reach the laptop, every few seconds for 30
  seconds, which covers a Wi-Fi still joining and a phone on mobile data
  for a moment [V 2026-11-29: on an Android phone with its Wi-Fi switched
  off at the scan and on four seconds after, the second try reached the
  laptop]; 0.4.8 made one try of ten seconds. The check is different: with `--adb` it makes the
  phone connect over USB while the phone may still be asleep or locked,
  and Android keeps a dozing or locked phone's Wi-Fi saving power and its
  local traffic held back. The most common cause of a failed check in our
  runs: [V 2026-11-28] with its screen off, an Android phone on the
  laptop's Wi-Fi answered neither the laptop nor the check; woken, it did.
  [V 2026-11-29] Woken over USB but left locked, it failed the check
  several times, the laptop reaching it and it not the laptop; unlocked
  with its screen on, it passed, twice, once with a VPN tunnelling the
  laptop's traffic. `--adb` now wakes the screen, tries for about fifteen
  seconds and says when the phone is locked; with those retries it passed
  with the phone woken and still locked.
- **The same network.** Both on the same Wi-Fi; the phone not on mobile
  data. A guest network often keeps its devices from reaching each other
  [I]. [V 2026-11-28] With the phone off Wi-Fi it could not reach the
  laptop.
- **A VPN on the laptop that routes everything** may drop connections
  from the local network unless its local-network access is allowed [I];
  allow it, or disconnect the VPN for the session. In our runs it was not
  the cause: [V 2026-11-28, 2026-11-29] with such a VPN up, the one-way
  failures (the laptop reaching the phone, not the phone the laptop)
  came and went with the phone's state, and the check passed with the
  tunnel up once the phone was unlocked; with the packet filter the VPN
  loads switched off (`sudo pfctl -d`), a locked phone still failed. The
  rules such a VPN loads can be read with `sudo pfctl -s Anchors` and
  `sudo pfctl -a <anchor> -sr`.
  With `--adb`, `scripts/phone-reach.sh` says which way a block runs.
  With such a VPN up, the
  address the CLI picks by itself can be the tunnel's [V `default_route_ip`
  in `phone.rs`]: the phone refuses it when it is not a private address,
  or cannot reach it when it is. Pass `--listen <the Wi-Fi address>:0`,
  which `scripts/phone-reach.sh` prints.
- **A VPN on the phone** can stand in the way the same; the Android app's
  dialog says so ([`mobile/android/README.md`](../mobile/android/README.md)).
- **The laptop's firewall** must let the connection in: on macOS, allow
  incoming connections for `agent-signer` when asked [I].
- **On an iPhone**, the app asks once for access to the local network
  [V `NSLocalNetworkUsageDescription` in `mobile/ios/OwnerApp/Info.plist`].
  If it was declined, turn it on in the Settings app under Privacy &
  Security → Local Network [I].
- **USB alone does not do it with the CLI as it is.** Forwarding a port
  over USB (`adb reverse`) makes the laptop the phone's own loopback
  address, and the phone refuses a session there [V `parse_qr` in
  `mobile/owner-core/src/ffi.rs`]; it accepts a private or link-local
  address only [V `is_local_host` in `mobile/owner-core/src/request.rs`].
  The forwarded port answers at every address of the phone's own, a
  private one among them, and a session whose code names that address
  runs [V 2026-12-25, a health check and a handover's proof of possession,
  the Android owner app 0.4.25 with core 0.4.1]. The CLI's code names the
  address the CLI listens on and no other, so it cannot ask for such a
  session by itself (#616).
- **No shared Wi-Fi at all:** the laptop can join the phone's hotspot. The
  laptop then reaches the chain through the phone's mobile data [I].
