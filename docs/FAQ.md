# FAQ

Practical questions about running an AI agent on an agent-keys account. Each
answer says what works today and what does not yet; the project runs on Base
Sepolia (testnet), and internal reviews, not a professional audit, are all
the code has had (see the last section).

The words used below:

- **agent key** — signs the agent's operations automatically; lives in a
  secure element on the machine the agent runs on;
- **owner key** — the account's root: changes or revokes the agent's
  mandate; used rarely, a human may confirm it;
- **recovery key** — a cold key that can only take the owner role over if
  the owner key is lost ([`RESILIENCE.md`](RESILIENCE.md));
- **mandate** — what the agent may do, enforced on-chain by `AgentPolicy`:
  allowed contracts and functions, a cap per operation, a budget for each
  period and a total over the mandate's life, per-token limits, an expiry
  ([`KEY_POLICY.md`](KEY_POLICY.md)).

---

## 1. "I have a Linux laptop (it probably has a TPM 2.0, I'm not sure) and one or two USB drives. The agent will manage up to $100. I don't need special security. What do I do?"

That fits what works today. Plan: agent key in the laptop's TPM, owner key
and recovery key as encrypted files on the two USB drives.

**1. Check the TPM.** Almost every laptop since ~2016 has one, often a
firmware TPM (Intel PTT, AMD fTPM) that must be enabled in the firmware setup.

```sh
ls /dev/tpmrm0                                   # exists → the kernel sees a TPM
cat /sys/class/tpm/tpm0/tpm_version_major         # must print 2
```

If `/dev/tpmrm0` is missing, enable "TPM", "PTT" or "fTPM" in the firmware
setup and reboot. Without a TPM, a supported alternative for the agent key
is a TROPIC01 devkit ([`TROPIC01.md`](TROPIC01.md)); a software key is not
allowed for an agent with money (it would be a file, which is what the
project exists to avoid).

**2. Install and build.**

```sh
sudo apt install libtss2-dev libclang-dev git build-essential
sudo usermod -aG tss "$USER"                      # TPM access; log out and back in
curl https://sh.rustup.rs -sSf | sh               # Rust
git clone --recursive https://github.com/postcryptum-research/agent-keys.git
cd agent-keys/signer && cargo build -p agent-signer --features tpm
B=target/debug/agent-signer
```

**3. Create the keys.**

Keys are created under the TPM's storage root key at `0x81000001`. Many
distributions persist one there already. If `key create` says "no storage
parent at 0x81000001", there is none yet, as on a new virtual machine:
create it once with tpm2-tools:

```sh
sudo apt install tpm2-tools
tpm2_createprimary -C o -g sha256 -G ecc -a 'fixedtpm|fixedparent|sensitivedataorigin|userwithauth|restricted|decrypt|noda' -c srk.ctx \
  && tpm2_evictcontrol -C o -c srk.ctx 0x81000001
```

(`noda` keeps the parent usable for making keys while the TPM is in a
dictionary-attack lockout; it has no password to guess.)

Then:

```sh
$B key create --handle 0x81010011                           # agent key, inside the TPM
$B key create --keyfile /media/$USER/USB1/owner.json        # owner key, encrypted (asks a passphrase)
$B key create --keyfile /media/$USER/USB2/recovery.json     # recovery key, on the second drive
```

Each `key create` prints the public key. Write the passphrases down
somewhere safe: they cannot be recovered. Copy each file to a second place
too (another drive, a cloud folder — the file is useless without the
passphrase).

**4. Write the agent config** (start from `signer/agent.tropic01.base-sepolia.json`;
every field is specified in [`AGENT_CONFIG.md`](AGENT_CONFIG.md)).
**Delete its `account` line first**: it pins the project's demo account, and
with it left in, `account status` prints that account, not yours. Then set:

- `"agent": {"tpm": "0x81010011"}` and `"agentPublicKey"` with the `x`, `y`
  that `key create` printed for the agent key (replacing the template's) —
  so the owner can revoke or rotate from a machine without this TPM, or
  after the TPM was cleared;
- `"owner": {"keyfile": "/media/…/owner.json"}` and `"ownerPublicKey"` with
  the `x`, `y` that `key create` printed — so the agent never needs the
  owner's drive plugged in;
- `"recovery": {"keyfile": "/media/…/recovery.json"}` and `"recoveryDelay"`:
  how long that key waits before it can take the account over, in seconds
  (`259200` is three days, in which you can stop a recovery that is not yours),
  or `"none"` for a key that takes over at once
  ([`RESILIENCE.md`](RESILIENCE.md) §3.4 says how to choose);
- the **mandate** in `"policy"`: which contracts and functions the agent may
  call (`allow`), `maxValuePerOp` and `budget` in wei, `validUntil` (a Unix
  time), and for tokens a `tokens` entry with a limit per operation and a budget
  (for $100 in USDC: e.g. `maxPerOp` 20 USDC, `budget` 100 USDC, in 6-decimal
  units) that also says who may be paid: a list of the only addresses the
  token may go to, x402 sellers among them, or `"none"` for a token only a
  venue charges (a mandate cannot say "anyone", #514);
- a new `permissionId` (any 4 bytes, e.g. `0x61676e74`).

**5. Fund the account and start.**

The CLI reads an `.env` (outside the repository) with `BASE_SEPOLIA_RPC_URL`
(or your chain's RPC) and `BUNDLER_URL` (e.g. Pimlico's public endpoint).
A gas wallet (`GAS_WALLET_KEYFILE`) is optional — see "Do I need a bundler or
a gas wallet?" below.

```sh
$B account status --agent my-agent.json --env-file .env     # prints the account address
# send up to $100 of ETH or tokens to that address (some ETH for gas)
$B op send --agent my-agent.json --env-file .env --target <an allowed contract> --data <calldata>
#   ↑ the first operation also deploys the account
# now write the address into my-agent.json:  "account": "0x…"
$B owner add-recovery --agent my-agent.json --env-file .env  # plug in USB1 and USB2; enter the owner passphrase
```

Pin `account` right after the first operation. Until then the CLI derives
the address from the keys and the mandate, so a new agent key or an edited
mandate would point it at another, empty address; and `permission add` and
`permission rotate` refuse to run without the pin. `add-recovery` reads the
recovery file on USB2 for its public key only (no passphrase).

This walkthrough decrypts the owner file on the agent's laptop for the
setup, which [`KEY_POLICY.md`](KEY_POLICY.md) rule 5 advises against. If you
have another machine, do the owner steps (`owner add-recovery`, later
`permission …`) there, with a copy of the config.

Then point the agent at `agent-signer op send …` (or one of the
[examples](../examples/README.md), such as AgentKit, or the
[agent skills](https://github.com/postcryptum-research/agent-keys-skills)).

**What you get:** the agent key cannot be copied off the laptop; a hacked
laptop can spend at most what the mandate allows; you can revoke the agent
from any machine where you have the owner drive, its passphrase and the
config (with `account` and `agentPublicKey` in it).

**What to know:** today this runs on Base **Sepolia** (testnet). For real
money on Base, the project has to deploy its modules there first — once, for
everyone (see "Who deploys the contracts?" below); you deploy nothing
yourself. A firmware update that clears the TPM loses the agent key —
harmless: create a new one, put it in the config (`agent`,
`agentPublicKey`) and `permission rotate` with the owner drive.

---

## 2. "I have a Mac, I can buy whatever devices you recommend. The agent will manage up to $100k, not continuously: I want a schedule — on which days it may spend how much, and on what. What do I do?"

The design supports this, but **not everything it needs is built yet**. Here
is the target setup, and which parts are missing.

**Target setup:**

| Role | Where | Status |
|---|---|---|
| agent key | the Mac's Secure Enclave | **works today** — run on an Apple M1, keys on-chain ([`SECURE_ENCLAVE.md`](SECURE_ENCLAVE.md)) |
| owner key | a separate device with a button: a YubiKey 5 (PIV, P-256) | **works today** — PIN and a touch per signature; root of the Base Sepolia account since 2026-11-02, run on macOS too ([`YUBIKEY.md`](YUBIKEY.md)). Nitrokey 3, Ledger and Trezor: not supported, there is no backend for any of them. A Ledger was run once (2026-11-21): its OpenPGP app gives the P-256 signature the account takes, with weaknesses that stand in the way; the other two were studied only ([`OWNER_DEVICES.md`](OWNER_DEVICES.md)) |
| owner key, the other way | the owner's phone: the project's own app, the key in the Android Keystore or the iPhone's Secure Enclave, a fingerprint or Face ID per signature, the operation reviewed on the phone's screen before signing | **development builds only** — the loop passed on a real iPhone against a local chain, and on a real Android phone against a local chain and on Sepolia and Arc testnet, where it signed the owner's operations; no store distribution, the app is installed with `adb` or from Xcode ([`MOBILE_OWNER_PLAN.md`](MOBILE_OWNER_PLAN.md), [`MOBILE_DEV_MODE.md`](MOBILE_DEV_MODE.md)) |
| recovery key | an encrypted file on two USB drives in different places | file: works today; behind a delay: built, on a chain whose deployments file names `timelockedP256RecoveryValidator` (the five test networks since 2026-12-24, [`DEPLOYMENTS.md`](DEPLOYMENTS.md)). Elsewhere the recovery key takes over at once ([`RESILIENCE.md`](RESILIENCE.md) §3.4) |
| money | most of it **not** on the agent's account — in an owner-controlled vault; the agent's account is topped up per period | operational, works today |

**The schedule.** Each mandate has a time window — `validAfter` (start) and
`validUntil` (end) — that the EntryPoint enforces. The owner installs
several mandates for the same agent key, each with its own window, budget,
token limits and allowed contracts, e.g.:

- "Mon–Fri of this week: up to 5,000 USDC per day" — one mandate per day;
- "the 1st of the month: payroll up to 40,000 USDC".

**Who receives a token transfer.** A mandate allows contracts and
functions and caps token amounts per operation and in total, and each token
entry also says who may be paid (`payees`,
[#66](https://github.com/postcryptum-research/agent-keys/issues/66), on Base
Sepolia since 2026-11-20): a list, and the token may go to the listed
addresses only, or `"none"`, and the agent names no recipient of it at all.
A new mandate cannot leave the recipient to the agent (`"anyone"`, refused
since #514); a new x402 seller is the owner's to add, with `permission
rotate --add-payee`, which the agent's refusal names, as does `x402
quote`, which asks a price without paying; several sellers are added in
one rotation. What a list does not
bind (allowances that already exist, and other allowed contracts that hold
an allowance from the account) is in
[`AGENT_CONFIG.md`](AGENT_CONFIG.md#who-a-token-may-be-paid-to).

Each mandate is one agent config file with its own `permissionId` and
`policy.validAfter` / `validUntil`, and with `account` pinned;
`agent-signer permission add` installs
it next to the others (an owner operation). The agent uses the config of the
window it is in; outside every window it can do nothing. Install the
calendar ahead (one owner session for a month), or week by week.

Shown on Base Sepolia (2026-10-20): a window permission
(`signer/agent.window-demo.base-sepolia.json`, opening four minutes after
installation) was added next to the agent's everyday one (tx
`0x11032de8dcec0a361d2f18118049ad182d2fb2c3807be291ae3cbded8dd0f2b6`); an
agent operation under it before the window opened was refused by the
EntryPoint (`AA22 expired or not due`), and the same operation right after
it opened went through (tx
`0x64b99b7b0126fd0a20967d98dcdc84bf4766787b3992dd32ecec1607139aef0e`).

**Sequence** (step 3 waits for the mainnet deployment, the time lock in step 4 is not built):

1. Run [`SECURE_ENCLAVE.md`](SECURE_ENCLAVE.md) on the Mac (build, hardware
   test, `key create --enclave agent`).
2. Buy a YubiKey 5 (owner) and two USB drives (recovery file copies). Set
   the YubiKey up as in [`YUBIKEY.md`](YUBIKEY.md).
3. Once the project's modules are on Base mainnet (a one-time deployment for
   everyone), either let the account pay its own gas or run your own sponsor
   (deploy a `WhitelistPaymaster` you own, `paymaster deposit`,
   `paymaster sponsor --budget --max-per-op`).
4. Create the account with the owner on the YubiKey
   (`"owner": {"yubikey": {"slot": "9c"}}`), install the recovery key
   with a delay (`"recoveryDelay"`, [`RESILIENCE.md`](RESILIENCE.md) §3.4),
   run `agent-signer health` on a timer, and rehearse a recovery once with a
   small amount.
5. Put the $100k in an owner-controlled vault (an owner Safe or a separate
   account), not on the agent's account.
6. Install the calendar of mandates (`permission add`, one per window) and
   top the agent's account up before each window to that window's budget.
7. Monitor the account's events; run `key check` on the owner device monthly.

**Why the money should not sit on the agent's account:** the mandate bounds
what the agent can do, but the smallest possible exposure is "what is on the
account right now". A compromised Mac can spend at most the current period's
budget — not the $100k.

**Before $100k, also:** a professional audit of `AgentPolicy`, the
validators and `agent-signer`; the modules deployed on Base mainnet; and a
time lock on recovery. Those are the prerequisites, not options. (The Secure
Enclave run and the owner device backend, once on this list, are done.)

---

## 3. More questions

### Does the agent sign whatever it is told?

The chip does: it signs any 32 bytes it is handed. What a signature can then
do is held by three layers, each against a different failure, and only the
last one holds when the machine itself is taken.

1. **The chip keeps the key, not the judgement.** It receives the
   operation's hash and returns the signature, and it cannot see what the
   hash stands for ([`WALKTHROUGH.md`](WALKTHROUGH.md#what-the-chip-receives-and-returns)).
   The one rule it can hold is about the machine: a TPM key sealed to PCRs
   signs only while the boot state matches ([`AGENT_CONFIG.md`](AGENT_CONFIG.md),
   the key locations). It asks no person, since the agent runs on its own.
   What it guarantees is that the key cannot be copied.
2. **The CLI checks what it can before it asks the chip.** These checks
   catch a confused or prompt-injected model before anything is signed:
   - a bundler's gas and fee figures are taken only up to twice the CLI's
     own estimate and twice the node's fee
     ([#148](https://github.com/postcryptum-research/agent-keys/issues/148);
     "Do I need a bundler or a gas wallet?" below);
   - `x402 fetch --max-amount` caps the price the agent pays;
   - the MCP server offers a model the agent's five tools and none of the
     owner's, caps a call's value (`--max-wei`) and a payment
     (`--max-payment`) whatever the model asks, refuses private network
     addresses, and takes no path ([`MCP_SERVER.md`](MCP_SERVER.md)).

   The CLI does not judge a call against the mandate: that is the next
   layer's work. And malware that runs as the agent's user can skip the CLI
   and ask the chip directly, so these checks catch mistakes and do not stop
   an attacker.
3. **The chain decides what a signature can do.**
   - An operation outside the mandate is refused by the account, however it
     was signed: the walkthrough shows one signed by the chip and refused
     ([`WALKTHROUGH.md`](WALKTHROUGH.md#the-same-request-outside-the-mandate)).
     Through a bundler the refusal comes earlier, from the bundler's
     simulation, before the chip is asked to sign
     ([`SECURE_ENCLAVE.md`, section 14](SECURE_ENCLAVE.md#14-an-account-with-no-gas-wallet-a-public-bundler-2026-12-12)).
   - The mandate itself can never name the account, its EntryPoint, the
     project's modules, the policy beyond its own entries, or Permit2: the
     CLI refuses such a mandate before the owner signs it, and the policy
     refuses the account, the EntryPoint, itself and Permit2 at install as
     well.
   - The agent's key has no general ERC-1271: the policy refuses every
     off-chain signature except an x402 payment or a trading order that was
     registered on chain first and booked against the budget
     ([`ERC1271.md`](ERC1271.md)). A Permit2 permit or a login "as the
     account" signed with the agent's key binds nothing.
   - The owner revokes the agent in one transaction (`permission revoke`),
     and the owner or a guardian the owner names can pause one of the
     mandate's venues or judges (`permission pause`).

So the key cannot leave the chip, and whatever the chip signs can do no more
than the mandate allows. What that leaves an attacker who holds the machine
is the next question.

### Can the agent raise its own limits?

No. The limits are the mandate, which the `AgentPolicy` contract keeps on
chain, and a change to it is an operation signed with the owner key
(`permission rotate`, `permission add`). The config on the agent's machine is
a description of the mandate: editing it changes what the CLI expects and
not what the chain allows. Where the agent meets a limit, the refusal can
name the owner's step, such as `permission rotate --add-payee` for a new
x402 seller, and the agent cannot take that step itself.

Two rules of the contract hold this, whatever software runs on the agent's
machine:

- **A mandate that would allow it cannot be installed.** The policy refuses,
  as a target of the agent's calls, the account itself, its EntryPoint, the
  policy beyond its entries for payments and orders, every validator the
  account has installed (the owner key's among them), and any module's
  install and uninstall functions
  `[V test_policy_install_refusesSelfTargets,
  test_policy_install_refusesTheAccountsValidatorsAndModuleHooks]`.
- **A call outside the mandate is refused when the account checks the
  operation.** A test sends such calls from the agent's place, with the
  agent's key: 28 to the agent's own account (among them to replace its
  code, grant access and install a module that may act for it), five to the
  validator that holds the owner key and six to the policy. Each is refused,
  and the account's root, code and mandate read the same after them
  `[V the_mandate_holds_the_vectors_from_the_agents_seat]`
  ([`FUZZING.md`](FUZZING.md#the-agents-seat-lists-of-calls-through-the-whole-stack)).

All of it stands on the owner key being out of the agent's reach: whoever has
both keys is the owner. Keep it on another device, such as a phone or a
YubiKey ([Do I need a Ledger, YubiKey or
Trezor?](#do-i-need-a-ledger-yubikey-or-trezor)).

### My agent's computer was hacked. What can the attacker actually do?

Assume malware can do whatever the agent's user can do — that is the
realistic case, and the project does not try to tell them apart
([`KEY_POLICY.md`](KEY_POLICY.md)). So, while it is on the machine, it can:

- **use the agent key** — ask the TPM (or Secure Enclave, TROPIC01) to sign,
  exactly as the agent does. It gets *as much as the mandate allows*: the
  allowed contracts and functions, the per-operation cap, the budget, the
  token limits, until the expiry. It cannot **copy** the key: once the
  machine is cleaned, the key is safe again;
- **read every file the user can read** — the agent config (public data),
  the `.env` with RPC / bundler URLs and API keys, and the **gas wallet's key
  file** if you use one (a plain hot key: keep only a few dollars in it);
- **take the owner or recovery key if it can reach it** — an owner key file on
  a drive that is plugged in while you type its passphrase, or an owner TPM
  key without a root-only secret on that same machine. Keep owner keys off the
  agent's machine, or behind root (rule 3), and plug the owner drive in only
  for owner operations.

What it cannot do: sign messages for the account (no permits, no SIWE logins
— the policy refuses ERC-1271, except x402 payments it registered within the
mandate's token budget), change the mandate, or act beyond it.
What you do: end the agent's key with the owner key, from another machine.
`agent-signer permission revoke` does it at once and needs nothing else.
One case asks for a word more: the RPC does not show the transaction that
installed the mandate, where its venues and its paymasters are listed, so
the CLI cannot tell whose allowance to take back. It stops there and names
two options; add `--leave-unread-allowances` to end the key now, and clear
what allowance is left afterwards
([the gas](AGENT_CONFIG.md#the-gas-a-ceiling-on-its-price)). A
permission for a new agent key is then installed with `permission add`,
under the same id or another, and its spent amounts start from zero. When a
new agent key is already at hand, `permission rotate --old-id <its own id>`
does both in one operation and keeps the permission's spent amounts. It
replaces an installed permission, so it is run instead of the revoke, not
after it: a revoked permission is refused there, with `permission add`
named `[V a_revoked_permission_is_added_again_not_rotated]`.
The revoke takes effect in its block, including for x402 payments the agent
had already signed: none of them can settle any more.

### A mandate is public on chain. Isn't that a map for an attacker?

Yes: whoever probes the agent can read what it may do. The limits are on
chain because a check inside the signer runs on the machine an attacker
reaches, and the account's check does not; the same openness lets anyone
check what an agent may do: `permission read` reads a mandate from the chain
by the account's address, or by the agent's id in an ERC-8004 identity
registry, with no config
([`AGENT_CONFIG.md`](AGENT_CONFIG.md#reading-a-mandate-without-the-file)).
The cost is kept down by keeping the mandate no
wider than what the agent does: `permission review` shows what the agent
never used under it and writes a narrower config, installed in place with
what was spent kept. How to choose the window, the budget and the payee
lists, and how to be told before a budget runs out:
[`AGENT_CONFIG.md`](AGENT_CONFIG.md#choosing-the-window-and-the-budget).

### Realistic failures — what breaks, and what happens then?

The common ones, roughly from most to least likely:

| What happens | Effect | Fix |
|---|---|---|
| you forget the passphrase of an owner/recovery key file | that key is gone | run `key check` now and then; keep the passphrase written down somewhere safe |
| a BIOS/firmware update or "Clear TPM" wipes a firmware TPM | the TPM's keys are gone | agent key: create a new one, `permission rotate`. Owner key in that TPM: use the recovery key |
| the laptop is lost, stolen or replaced | its TPM / Secure Enclave keys are gone for you — and a thief may still use an unsealed TPM key (e.g. by booting another OS on it) | revoke or rotate the agent with the owner key right away; a PCR-sealed agent key (`key create --pcrs`) refuses to sign under another OS |
| a USB drive dies after a few years | that copy of a key file is gone | keep two copies on different media |
| the mandate expires (`validUntil`) | the agent stops — by design | renew it with the owner key |

An ordinary OS reinstall does **not** remove TPM keys, and a reboot never
does. Losing the agent key costs nothing but a rotation; losing the owner key
is what the recovery key is for; losing both freezes the account for good
([`RESILIENCE.md`](RESILIENCE.md)).

### And if a device is stolen, not lost?

Then the thief holds the chip, and the answer depends on which key is in it
(the table is in [`HOW_IT_WORKS.md`](HOW_IT_WORKS.md#if-a-device-is-stolen)):

- **The agent's machine:** the key cannot be copied, but the chip signs for
  whoever gets the machine running, since the agent key has no PIN. The damage
  is held to the mandate until you revoke or rotate the agent with the owner
  key. Not nothing: bounded.
- **The owner device:** nothing without its PIN or biometric, everything with
  it. Take root with the recovery key and retire the stolen key.
- **Both:** only the devices' own locks and the speed of your recovery stand
  between the thief and the account.
- **The recovery file with its passphrase:** root, at once if the key was
  installed with `"recoveryDelay": "none"`, and otherwise only after a start
  that is seen on chain and the delay you chose. While you hold the owner key,
  `owner replace-recovery` puts a new recovery key in its place, a start made
  with the stolen one goes with it, and the stolen file opens nothing
  ([`HOW_IT_WORKS.md`](HOW_IT_WORKS.md)).

### How do I notice that somebody is recovering my account?

`agent-signer health --agent <config>` reads the chain and says what needs the
owner: a recovery that was started, a root or a recovery key that is not the
one you expect, a mandate that has ended, is paused, is not as the config says
or allows something the config does not name, and a venue or a token
paymaster of the mandate that holds no allowance, where the agent is
refused until you give one. It opens no key, signs nothing
and needs only the RPC, so it can run on a timer:

```sh
# every hour; a mail only when something needs you (exit code 2) or the check could not be made (1, or 3: the node gave no one block to check at)
0 * * * * out=$(agent-signer health --agent agent.json --env-file .env --owner-key <fingerprint> --recovery-key <fingerprint> 2>&1) || echo "$out" | mail -s "agent account" you@example.org
```

The two fingerprints are what `owner status` prints: give them, since the
command can only tell a changed key from the one you expect. Whoever takes the
agent's machine can silence what runs there, so run a second one elsewhere. A
recovery key without a delay takes over in one step, and `health` can only tell
you afterwards.

What the mandate allows beyond the config is read from the transaction that
installed it, which the command finds through the chain's earlier state. An
RPC that keeps recent state alone stops answering for an install some time
after it; the command then exits with 1 and names `--from-block`: give it the
block of that transaction, as `permission show --installed` prints it.

### The phone scanned the code, and the laptop waits for nothing

The phone cannot open a connection to the laptop: they are not on the same
network, or a VPN on either side, a firewall or a guest network stands in
between. A phone locked when the code appears is no obstacle: it connects
after it is unlocked and has scanned. `scripts/phone-reach.sh` checks the
connection in two minutes and prints the address to give owner commands
(`--listen <address>:0`); with an Android phone on USB, `--adb` checks it
from the phone itself (keep that phone unlocked: a locked one holds its
traffic back). Where no network carries the connection at all, an Android
phone can run the session over its USB cable (`--phone-host`). That, a
code that does not scan, and the rest:
[`PHONE_SESSION.md`](PHONE_SESSION.md).

### How do I move the owner key to a new device?

One command, signed by the current owner key (or by the recovery key after
`owner recover`, with `--as-recovery`). The new key first shows that it can
sign: the handover is a single step with no way back except the recovery
key, and a key nobody can sign with takes the account with it. The agent's
key is refused as the new root (#653): the account would then answer to
the agent alone, and the mandate would bound nothing.

```sh
# the new key is on this machine: name it as the config will
$B owner set-root --agent agent.json --validator <P256Validator> --retire <the old validator> \
    --not-a-phone --new-key '{"yubikey": {"slot": "9c"}}'

# the new key is on another machine: this prints a challenge and waits
$B owner set-root --agent agent.json --validator <P256Validator> --retire <the old validator> \
    --public-key <x>,<y> --not-a-phone
# there, with the key:
$B key prove --key '{"tpm": "0x81010010"}' --challenge <the line printed above>
# paste the one line it prints back into the waiting command
```

If the new key goes on the validator contract the old one uses
(`--validator` equal to `--retire`), a recovery key must already be
installed (`owner add-recovery`): root stands on it for the length of the
operation.

A device that asks before it signs asks here too: a YubiKey wants its PIN
and a touch during `--new-key` or `key prove`, a key file its passphrase.
A line pasted wrong does not end the wait: the command says so and reads
the next one until the challenge expires.

Then put the new key in the config as `owner`. A phone's key goes with
`--to-phone <label>` instead, and the phone shows the key in a session.
`--no-proof-of-possession` hands the root over without the proof; the
command says what that risks.

### Why not an EOA?

Every secure element speaks NIST P-256; none speaks secp256k1, and an EOA is
secp256k1 + `ecrecover`. The first prototype ([`legacy/`](../legacy/)) hit exactly
that wall. Account abstraction removes it: the chip stays a P-256 signer, and
the smart account checks that signature itself.

The curve's origin is no longer a riddle. In October 2026 the seeds the NIST
curves were derived from were shown to be the output of the POSIX `drand48`
generator seeded with the Unix time of the moment, P-256's on 1997-08-16;
the author of the bounty that asked for them re-ran the derivation and
writes that a choice of the moment leaves barely 30 bits of freedom, too
few to have aimed at a small class of weak curves
[V [words.filippo.io/seeds-solved](https://words.filippo.io/seeds-solved/),
2026-10-16; the seeds' derivation re-run for #738]. A data point on the
curve's choice, not a proof about the curve: what the chips can sign
decides it ([`POST_QUANTUM.md`](POST_QUANTUM.md)).

### Do I need a Ledger, YubiKey or Trezor?

Only for setups that hold real value, as the **owner** key — a separate
device with a button. For small amounts, owner and recovery keys as encrypted
files on USB drives are enough. A YubiKey 5 works as the owner key today
([`YUBIKEY.md`](YUBIKEY.md)); Ledger and Trezor are not supported: there
is no backend for either. A first experiment showed that a Ledger can give
the signature the account takes, and what would have to be solved before it
could hold an owner key ([`OWNER_DEVICES.md`](OWNER_DEVICES.md), the end of
section 2). Ledger and Trezor do not suit the
agent key: they want a button press per signature. A YubiKey slot is
accepted as the agent key only with PIN policy never and touch policy
never; the CLI refuses any other slot for that role.

### Which machines and which networks?

**Machines** for the agent key: Linux with a TPM 2.0, Windows with a TPM 2.0,
a TROPIC01 USB devkit and a Mac's Secure Enclave (all four verified).

**A server or a virtual machine:** the Linux `tpm` backend works as it is
against a virtual TPM. That is checked against the software TPM that QEMU,
libvirt and Proxmox use (`scripts/tpm-check.sh --swtpm`) and on an Azure
Trusted Launch VM; other clouds were not run. What changes there is who
else can reach the key: the host, and whoever may copy the VM. On Azure a
VM made from a snapshot signed with the same key
([`SERVER_KEY_STORES.md`](SERVER_KEY_STORES.md)). On a cloud VM:

- **The agent key only.** Keep the owner and recovery keys off it:
  whoever administers the cloud account can run commands as root in the
  VM and copy it ([`KEY_POLICY.md`](KEY_POLICY.md), rule 3).
- **Make the storage parent once** (question 1, step 3). On Azure the
  vTPM had room for three persistent objects of ours: the parent, the
  agent key, and one spare for a rotation.
- **A managed OS disk, not an ephemeral one**: an ephemeral disk can lose
  the key on a reimage.
- **No rights over disks, snapshots or VMs** for the VM's own identity.
- **Snapshots and restore points of the VM are copies of the key**: on
  Azure a VM made from either signed as the agent. Treat images and
  backups of the VM the same way. Whoever may make them can sign.
- **An `--auth-file` does not help here**: it is on the same disk, and
  every copy starts with a clean lockout counter.
- **Seal to PCRs only after the VM has restarted once**: on Azure, PCR 7
  changed between the first and the second boot.
- **Make the key with a CLI that includes #43.** Such a key, made without
  `--auth-file`, signs through a lockout; an older one does not, and on a
  virtual TPM three hard power-offs after signatures lock it out. If
  yours is older, make a new key and rotate onto it.
- **After any incident in the cloud account, rotate the agent's
  permission** (`permission rotate`), even if the VM looks clean: a copy
  taken during the incident signs until then.

**Networks:** every EVM network that has the contracts it needs — the
ERC-4337 EntryPoint v0.7, ZeroDev Kernel v3.3 and its factory, a P-256
signature precompile (RIP-7212; on Ethereum mainnet EIP-7951), and the
canonical CREATE2 deployer — plus this project's modules, deployed once per
network. Today: Base Sepolia, Sepolia, Arc testnet, BNB Smart Chain
testnet and Arbitrum Sepolia. Base mainnet has
all the prerequisites; the modules are not deployed there yet.

### What if one part of the policy has a bug, a venue's decoder or the Safe judge?

On the test networks since 2026-11-28 ([`DEPLOYMENTS.md`](DEPLOYMENTS.md)),
the policy is divided into a fixed part and parts each mandate pins: the
decoder of each venue, and the judge that reads a Safe transaction
([#251](https://github.com/postcryptum-research/agent-keys/issues/251)). A
faulty part can be switched off without switching off the policy, and so
without stopping every agent:

- **The guardian pauses it.** The owner may name a guardian for a mandate
  (`agent-signer permission guardian`). The guardian, or the owner, pauses
  one part of that mandate (`permission pause`): the policy refuses the
  agent's calls through it, and the rest of the mandate runs. The guardian
  can lift its own pause and do nothing else: it never lifts the owner's,
  widens no mandate and moves no funds. A venue's pause reaches the orders
  the agent registered there before it: the account vouches for none of
  them while the pause holds, so the venue cannot settle them.
- **The tools stop using it.** A deployments file can mark a module as
  withdrawn: no mandate is installed with it, and the CLI refuses the
  agent's use of it (#317;
  [`DEPLOYMENTS.md`](DEPLOYMENTS.md#withdrawn-modules)).
- **The owner rotates it out.** A new mandate without the part, or with a
  fixed one, replaces the old in one operation (`permission rotate`), which
  keeps the guardian and the pauses of the parts it keeps.
- **The phone refuses it.** A phone build that no longer lists a part
  refuses every mandate that pins it.

There is no switch for every account at once: the rules of ERC-4337
(ERC-7562) let the policy read only the account's own storage while it
checks an operation, so a pause is set per mandate
([`ARCHITECTURE.md`](ARCHITECTURE.md#switching-a-module-off)).

### Who deploys the contracts — every user, or the project once?

The project, once per chain, for everyone. The modules — `P256Validator`,
`P256Signer`, `AgentPolicy`, `SafeNonceAssert`, `P256RecoveryValidator`,
`TimelockedP256RecoveryValidator`, and the venue decoders and the Safe judge (`SafeShapes`) a mandate pins —
are shared singletons: no owner, no admin functions, all state keyed by the
calling account, so one deployment serves every user and no user can touch
another's. They go through the canonical CREATE2 deployer
(`0x4e59b44847b379578588920cA78FbF26c0B4956C`) with salt 0, so their
addresses depend only on their bytecode — the same on every chain, whoever
deploys them; anyone may run `contracts/script/Deploy.s.sol`, and the first
run makes them available to all. `AgentPolicy`'s three fixed parts,
`PolicyInstall`, `PolicyViews` and `PolicyRecords`, go the same way,
before the policy, which is constructed with their addresses and code
hashes: same parts, same policy, on every chain (#251). The instances on
the test networks predate those steps: each created its `PolicyInstall` in
its constructor, at the policy's own CREATE address, and answers its views
and registers x402 payments and orders itself.

What each user gets is their **account**: a Kernel proxy created by ZeroDev's
factory, automatically, by the user's first operation (it carries the
`initCode`) — no separate step. The `initCode` names a
`FactoryStaker` (`kernelFactoryStaker` in the deployments file), which
holds a stake at the EntryPoint and creates the account through Kernel's
factory: a bundler that enforces ERC-7562 accepts an account's first
operation only from a staked factory, because creating the account writes
the modules' slots for it
([#102](https://github.com/postcryptum-research/agent-keys/issues/102)).
It is ZeroDev's on Base Sepolia, Sepolia and Arbitrum Sepolia. On Arc
testnet and BNB Smart Chain testnet ZeroDev's instance holds no stake, and
the file names an instance of the same source that this project deployed
and staked
([`DEPLOYMENTS.md`](DEPLOYMENTS.md#a-staker-of-this-projects-own-staked)).
The account and its address are the same as through Kernel's factory
itself. The staker is not the account's: if its owner withdrew the approval of
Kernel's factory, the CLI says so and names the factory itself, which
bundlers that do not enforce the rule still take.

The exception is the gas sponsor: a `WhitelistPaymaster` has an owner who
decides whom it pays for and how much, so each sponsor deploys their own (its
address depends on the owner). Users who pay their own gas need none.

### Who pays for gas?

Plan for **the user paying** — that always works. The variants:

1. **The account pays for itself** (default). Keep some ETH on the agent's
   account; each operation is paid from it. The maximum possible gas cost of
   each operation counts against the agent's budget, so a compromised host
   cannot burn the balance on fees beyond the mandate.
2. **Your own sponsor.** Deploy a `WhitelistPaymaster` you own, deposit ETH
   into it and list your accounts with a gas budget and a per-operation cap
   (`paymaster sponsor --budget --max-per-op`). Useful for several agents, or
   to keep the agent's account free of ETH.
3. **Someone else's sponsor** — a service's paymaster, or an ERC-20 paymaster
   that takes gas in USDC. Works with any ERC-4337 paymaster; the CLI only
   speaks to the project's own paymaster today.
   **The mandate names the paymaster** (#514). An operation through a
   paymaster the mandate does not name is refused. For a sponsor nothing
   is charged, and it is to hold no allowance. A token paymaster takes the account's tokens for the
   gas, through an allowance the owner gave it; the mandate names it with
   the token and a price, and each operation through it is charged, to that
   token's limits, the most it can cost at that price
   ([`AGENT_CONFIG.md`](AGENT_CONFIG.md#the-gas-a-ceiling-on-its-price)).
   What the paymaster takes is its own reckoning: the charge bounds it
   while its price is at most the mandate's, and the account's allowance to
   it bounds it in any case. `permission add` and `permission rotate` give
   that allowance with the mandate, one budget of the token, and take it
   back with it (#561). An account created together with its first mandate
   has none yet: a creation cannot give one, the CLI names what is owed,
   and `permission allowance` is the owner's step. On a policy from
   before #514 any paymaster but the account is accepted and the
   allowance alone bounds a token paymaster's take (below).
   `WhitelistPaymaster` takes nothing from the account.

How the operation reaches the chain (next question) is a separate choice.

### Do I need a bundler or a gas wallet?

An ERC-4337 operation has to be put on-chain by *someone* sending an
ordinary transaction (`EntryPoint.handleOps`). Three ways:

| Who submits | What you need | Notes |
|---|---|---|
| **a public bundler** (e.g. Pimlico's free endpoint) | its URL (`BUNDLER_URL`) | the bundler pays the outer transaction and is repaid from the account or the paymaster; no hot key of yours involved. Public endpoints have rate limits (Pimlico's free one: about 20 requests per minute). |
| **a bundler you run or rent** | its URL, possibly an API key | same, without others' rate limits |
| **`agent-signer` itself** | a **gas wallet**: a small hot key with ETH (`GAS_WALLET_KEYFILE`) | the CLI sends `handleOps` from it; the EntryPoint repays it from the account's deposit or the paymaster's, so it only needs a float. It is a plain key file — keep a few dollars in it. |

A bundler proposes the gas limits and fees the hardware signs, and is paid
from them. The CLI takes each gas figure only up to twice its own estimate
(for `preVerificationGas`, twice the larger of its own 100000 and the
operation's L1 calldata cost) and each fee, a raised fee floor included, only
up to twice the node's `maxFeePerGas`; beyond that it refuses to sign and
names the figure ([#148](https://github.com/postcryptum-research/agent-keys/issues/148)).
The floor a bundler names in its refusal is held to that bound as the
`maxPriorityFeePerGas` it becomes, before the operation is signed again
([#305](https://github.com/postcryptum-research/agent-keys/issues/305)).
[V] Pimlico's public endpoints priced at 0.67 to 0.82 times the node's
`maxFeePerGas` on Base Sepolia, Base, Ethereum and Arbitrum on 2026-11-25.

On a rollup whose bundlers fold the L1 data fee into `preVerificationGas`,
an honest figure can be above that ceiling, and the CLI would refuse every
operation there. [I] No such chain has been run with this CLI; the ceiling
was set from Base's figures. For such a chain the agent config takes
`bundlerPreVerificationFactor`, a whole number from 1 to 64 (1 when absent)
that multiplies the ceiling on `preVerificationGas` and no other bound
([#162](https://github.com/postcryptum-research/agent-keys/issues/162)),
for the agent's operations only. The mandate books an operation's gas
against its budget, so the budget still caps what a bundler takes there; a
sponsored operation is paid from the paymaster's deposit, which the budget
does not bound. The owner's and the recovery key's operations have no
mandate over them and keep the ordinary ceiling whatever the config says.
The factor widens what a bundler can take for that figure by exactly that
much, so set the smallest value the chain's honest bundlers need. With a factor above 1 the CLI prints the ceiling it applies
on every operation.

On a chain whose base fee has fallen far under a bundler's fixed floor, the
fee bound refuses an honest bundler too: on Sepolia on 2026-11-27 the node's
`maxFeePerGas` was 50000032 wei and Pimlico asked 1155000003, about 23
times as much ([#239](https://github.com/postcryptum-research/agent-keys/issues/239)).
The refusal then names `bundlerFeeFloorWei`. Set in the agent config (wei
per gas, at most 1000 gwei, no floor when absent), it lets a bundler's fees
for the agent's operations go up to that figure where twice the node's
`maxFeePerGas` is lower, and never lowers the node's bound. The mandate's
budget caps what the agent's operations then pay; a sponsored operation is
paid from the paymaster's deposit, which the budget does not bound. The
owner's and the recovery key's operations keep the node's bound. Without a
bundler the gas wallet is the other way on such a chain.

The node's fees, which the bounds above start from and which an operation
is signed with where no bundler publishes its own, are alloy's estimate
from the node, never under the node's own price (`eth_gasPrice`); every
transaction the CLI sends (`account fund`, `account create`, `handleOps`
from the gas wallet) is priced the same way. alloy's estimate is twice the
next block's base fee plus a tip, the median of the last ten blocks'
20th-percentile tips above zero, or 1 wei where none is. The CLI raises
the tip to the node's price less the base fee and the fee cap to the
node's price, so that at the current base fee the gas is paid at least at
the node's price; an estimate above it stays. On a chain whose base fee is
0 and most of whose blocks carry only unpaid system transactions, the
estimate alone is 1 wei. [V] On BNB Smart Chain testnet it was 1 wei over
about a quarter of the ten-block windows of the 1024 blocks read on
2026-12-20 (`eth_feeHistory`), while the node asked 0.1 gwei
(`eth_gasPrice`); [I] such a chain does not mine a transaction at 1 wei:
none under 0.05 gwei but its own system transactions was seen there, and
none at 1 wei was sent. Where alloy's estimate already reaches the node's
price nothing changes: [V] from the same two reads on 2026-12-20, so on
Base Sepolia and Sepolia; on Arc testnet the tip rose from 40 to 49 gwei,
the node's 69 gwei less its base fee of 20.

With a bundler, no gas wallet is needed: leave `GAS_WALLET_KEYFILE` unset.
[V] On 2026-12-12 an account on Base Sepolia was created by its agent's
first operation through Pimlico's free endpoint, with a `.env` of two
variables, the RPC's and the bundler's, and no key of ours in any file
([`SECURE_ENCLAVE.md`, section 14](SECURE_ENCLAVE.md#14-an-account-with-no-gas-wallet-a-public-bundler-2026-12-12)).
It is only required to submit `handleOps` yourself and for the commands that
send ETH from it (`account fund`, `paymaster deposit / sponsor / stake`);
those say so when it is missing.

**Gas in a token, through another party's paymaster.** With
`GAS_TOKEN_PAYMASTER=<address>` in the environment (or the `--env-file`),
the agent's operations go with that paymaster, which takes a token from the
account for the gas: Circle Paymaster takes USDC so, on the chains where gas
is not USDC. Three things hold it:

- The paymaster takes the token through an allowance, and the CLI sends no
  permit with the operation: the agent's key cannot sign one. So the owner
  gives the allowance first, and it is all the paymaster can take. It comes
  with a mandate that names the paymaster, one budget of the token
  (`permission add`, `permission rotate`), and `permission allowance` gives
  it again when it is used up. That command also gives the first one to an
  account created together with its mandate, whose creation gives none.
  Without it the CLI refuses before signing.
- The mandate's native budget does not count this gas; the token's limits
  do, where the mandate names the paymaster (#514): each operation is
  charged the most it can cost at the mandate's price, and the mandate's
  ceiling holds its price per gas. On a policy from before #514 nothing
  of the mandate counts it, and the owner's allowance to the paymaster is
  the bound on what an agent can spend on gas this way: it signs the
  operation's gas limits and fee, and it may bundle its own operations, so
  that the paymaster pays it the gas and takes the tokens for it from the
  account [I: from the paymaster's terms and ERC-4337's payment; not run].
  There, give a small allowance by hand and top it up.
- It is for the agent's operations only. An owner's operation is not sent
  through it: the phone accepts no paymaster it does not know.

[V] Run on a local fork of Base Sepolia on 2026-11-27 against Circle
Paymaster for EntryPoint v0.7
(`0x31BE08D380A21fc740883c0BC434FcFc88740b58`; its source tries a permit
only when one is sent, then takes the token by `transferFrom`). After the
owner's `approve` of 5 USDC, an agent's operation under a mandate whose
native budget was zero was included: 0.006368 USDC left the account for
gas and its ETH did not change. Each operation takes its maximum cost out
of the allowance and gets the unused part back as tokens, so the allowance
falls faster than the balance: by 0.02746 USDC for that operation. With
the allowance at zero the CLI refused before signing.

[V] On Base Sepolia itself, the same day: after the owner's approval of
5 USDC to the paymaster
(`0x9a9a97137d7322590db081e1437880f9019757a7cabf4de27b6973a537fd7f60`), an
agent's operation delivered by a bundler paid 0.006296 USDC for its gas and
no ETH: `0x3d7ba1d1bbe8d28f836bd7836ce84ebab457075f6a2704e19faf3193576cae70`.
The allowance fell by 0.0139 USDC. A bundler's own figure for the
paymaster's `postOp` gas was under the paymaster's floor and the first try
was refused for it; the CLI now keeps its own figure where the bundler's is
lower.

[V] On Arbitrum Sepolia, 2026-12-20, delivered by the CLI's own
`handleOps` from the gas wallet and not by a bundler: after the owner's
approval of 1 USDC to the same paymaster address, the agent's swap at
Uniswap paid 0.033012 USDC for its gas and no ETH, and the allowance fell
by 0.110695 USDC:
`0x97a25cec9c345c38dd7f7e37105c0fdb1f1aa7dde74ddd5c36d3148f22c81809`
([`DAPPS.md`](DAPPS.md#on-a-chain-the-first-run-on-arbitrum-sepolia-2026-12-20)).

These runs are the record of the path against Circle's paymaster. The
CLI's side of it is also held by a test of the local-chain suite,
`a_token_paymaster_takes_the_gas_in_its_token`
([#291](https://github.com/postcryptum-research/agent-keys/issues/291)), on
every pull request, against a stand-in paymaster
(`contracts/test/TokenPaymasterStandIn.t.sol`):
- the terms it reads: the token, the allowance left, and `postOp` gas of the
  paymaster's `additionalGasCharge` plus the CLI's margin;
- the refusal at a zero allowance, before anything is signed or sent;
- the agent's operations only: an owner's operation and a sponsored one go
  without it;
- what moves: the token, within the allowance, and neither the account's
  ether nor the mandate's native budget.

The stand-in takes the operation's most cost in validation and gives
nothing back, where Circle's takes it in validation too and returns the
unused part in `postOp` [V the swap on Arbitrum Sepolia above: 110695
USDC-units taken before its execution, 77683 given back after it]: an
unstaked paymaster may return no context, and the suite's gate
holds every operation to the rules of ERC-7562 unstaked
([`FUZZING.md`](FUZZING.md)).

If you run your own sponsor with these commands, the gas wallet is the
paymaster's owner: its plain key file then controls the paymaster's deposit
and stake, so keep the deposit small or keep that key off the agent's
machine. A paymaster of your own also needs its own deployments file (as
`contracts/deployments/84532.enclave.json` is): the deploy script reuses a
paymaster that the file already records.

### Do the contracts keep to the bundlers' validation rules (ERC-7562)?

Yes, and CI holds them to it on every pull request. ERC-7562 is the set of
rules a bundler applies to the validation step of an ERC-4337 operation: no
clock, no storage but the account's own, no banned opcodes, and a stake for
a factory or paymaster that keeps state. A bundler that enforces the rules
can simulate an operation and trust the result; an operation that breaks
them is refused, and a module that keeps breaking them is throttled. The
validation step runs this project's code (the P-256 validator, the signer,
the mandate's policy and the paymaster), so the rules bind these contracts
and not only the bundlers.

- **How it is held.** CI's `cli-and-erc7562` job takes every operation the
  command line's local-chain tests get included, replays it under the
  validation tracer of a bundler that enforces the rules (Pimlico's Alto),
  and gives each trace to that bundler's own checker. One operation that
  touches storage that is not the account's, or uses a banned opcode, fails
  the job ([`scripts/erc7562/`](../scripts/erc7562/README.md#in-ci-every-operation-of-the-clis-local-chain-tests)).
  A test policy that breaks each rule on purpose (`RuleBreaker.sol`) shows
  the checker catches it.
- **What it shaped.** The policy keeps its state in slots derived from the
  account (`keccak(account ‖ x) + n`); a mandate's time window goes back to
  the EntryPoint in the validation data instead of a read of the clock; an
  account's first operation goes through a staked factory
  ([#102](https://github.com/postcryptum-research/agent-keys/issues/102));
  and a pause is set per mandate, not for every account at once.
- **What a public bundler shows: nothing about the rules.** The keyless
  public bundlers on Base Sepolia included operations of test policies that
  break each rule `[V scripts/erc7562, 2026-11-20]`. That an operation went
  through one is no evidence of conformance; the gate is.
- **Limits.** One rule-enforcing implementation was run: Rundler, Voltaire
  and Skandha in their strict modes were not. The checker's version treats
  the P-256 precompile as a contract that is not deployed; ERC-7562 allows
  the RIP-7212 precompile on networks that have it, so the gate checks with
  it allowed ([`scripts/erc7562/`](../scripts/erc7562/README.md#limits)).

### Can it drive a Safe (Olas, Jinn)? Which AI frameworks work?

Yes: the account can own a Safe, and the mandate judges the Safe's
transactions call by call, including MultiSend batches; replays are refused
on-chain ([`ERC1271.md`](ERC1271.md)). Frameworks with a worked example:
Coinbase AgentKit, ElizaOS, Jinn and Olas
([`examples/`](../examples/README.md)), and agent skills for Claude Code
and other agents ([agent-keys-skills](https://github.com/postcryptum-research/agent-keys-skills)). Anything else that can run a command
(`agent-signer op send --json`) or call a function that sends one transaction
works the same way.

It can also pay for HTTP APIs with x402 (USDC on Base): each payment is
first registered on-chain against the mandate's token budget, then signed
([`ERC1271.md`](ERC1271.md#x402--registered-authorizations-implemented-since-agentpolicy-v6),
`agent-signer x402 fetch`). One registration costs one operation's gas, so
x402 suits payments well above a cent.

It pays x402's `exact` scheme, a stated price for one request. An option in
another scheme is passed over before anything is registered or signed:
`upto` (metered use, up to a maximum), `batch-settlement` (a prepaid channel
for many small payments) and `auth-capture` (an amount held in escrow)
`[V x402.rs: only_the_exact_scheme_is_payable]`.

The `batch-settlement` scheme has a command of its own, `agent-signer channel
pay`, for payments too small for an operation each: the agent pays an amount
into a channel with one seller, charged to the budget whole, and pays each
request with a signature ([`X402_CHANNELS.md`](X402_CHANNELS.md)). It is built
and tested on a local chain, its contracts are on four test networks since
2026-12-31 ([`DEPLOYMENTS.md`](DEPLOYMENTS.md)), and on that day one channel
was run on Base Sepolia with a seller built from the x402 project's own library
([`X402_CHANNELS.md`](X402_CHANNELS.md#a-channel-on-base-sepolia-2026-12-31)). How a
mandate could hold `upto` is a design, with nothing built
([#673](https://github.com/postcryptum-research/agent-keys/issues/673)).

### What does an operation cost, and how long does it take?

**Gas**, measured on Base Sepolia (whole transactions, from the receipts,
[`BENCHMARK.md`](BENCHMARK.md)):

| Operation | Gas | For comparison |
|---|---:|---|
| a simple agent call, account pays | ~154,000 | a plain ETH transfer from a normal wallet: 21,000 |
| the same, gas sponsored | ~163,000 | |
| the first operation (deploys the account) | ~700,000 | once per account |
| an owner operation (rotate the agent) | ~450,000 | rare |

The money depends on the network: multiply by its gas price (on rollups such
as Base, add the L1 data fee, which grows with the operation's size). On Base,
at ~0.01 gwei, a simple agent call is about 1.5 × 10⁻⁶ ETH of L2 gas — a
fraction of a cent; on a network with 10 gwei it would be a thousand times
more. A call
authorized by a P-256 signature costs about what one authorized by
`ecrecover` does where the precompile has RIP-7212's price (7,433 against
7,402 gas for the whole call), and half again as much at Ethereum's
EIP-7951 price (10,883); the overhead is the smart-account machinery, about
89k gas per operation over a bare call (86k at RIP-7212's price).

**Time**, from "the agent decides" to "the call is on-chain": signing takes
milliseconds in a TPM, about 2 seconds on the TROPIC01 devkit, about 1 second
to open an encrypted key file; then the operation waits for the next block
(Base: 2 s) plus the bundler's own delay — a few seconds in our runs.

### Is it audited?

Not by a third party. The reviews are internal — an AI auditor working with
the author — at testnet depth on Base Sepolia with no real funds, and are
not a professional third-party audit.

The code of others it builds on (Kernel, the EntryPoint, Safe, Solady, the
Rust crates, the phone libraries), with each one's version, latest release
and latest audit: [`THIRD_PARTIES.md`](THIRD_PARTIES.md).

An internal review on 2026-10-20 by a separate AI session found eight
issues: six fixed in code, one fixed in its code part (where the owner key
lives stays the deployer's choice), one documented; the fixes were
re-checked ([`AUDIT-2026-10-20.md`](AUDIT-2026-10-20.md)).

Two internal audits of a named commit followed: on 2026-11-24 (1 High, 1
Medium, 5 Low and eight notes, all resolved) and on 2026-11-27 (2 High, 1
Medium, 1 Low, filed as #244 to #247: three fixed, one accepted and
documented). A re-audit on 2026-11-28 found one Medium, in the Jinn example
(#262), fixed in #260 (merged 2026-12-01). The reports, each finding with its issue and its
pull request: [`../audits/`](../audits/README.md).

As of 2026-11-19 the internal review covers the whole codebase as code
([`audit/REVIEW-SCOPE-2026-11-19.md`](audit/REVIEW-SCOPE-2026-11-19.md)):
the on-chain policy and its P256 validator and signer, the recovery
validator and the whitelist paymaster; every hardware signer backend
(software, YubiKey PIV, TPM, TROPIC01, Apple Secure Enclave, Windows TPM);
the host CLI (bundler relay, x402, phone transport, DER and attestation);
and the mobile owner-core (the userOpHash, the request commitment and MAC,
the review screen, enrollment and the proof of possession).

Two hardware backends were exercised on real hardware in November 2026
(issue [#73](https://github.com/postcryptum-research/agent-keys/issues/73)
for the second). The TROPIC01 secure element had a hardware sign and verify
pass on 2026-11-19; the devkit still bootstraps its secure session from the
public factory pairing key (SH0, slot 0), so devkit custody depth is bounded
by that shared pairing secret until a provisioned pairing key replaces it.
The Apple Secure Enclave backend had a hardware pass on an Apple M1 on
2026-11-20: a 32-byte digest signed inside the enclave, the signature
verified, a fresh operation by the enclave key accepted on Base Sepolia, and
the key on chain shown to be the key in the enclave. The enclave gates key
use by device unlock only, with no presence or touch check
(`.privateKeyUsage`): the private key cannot be extracted, yet a signature
can be produced without a touch. One check has not been run: a key file
copied to a second Mac being refused when it tries to sign. By design it is
refused, since CryptoKit hands out only an enclave-wrapped blob that only
the originating device's Secure Enclave can unwrap; but this has not been
tried, for want of a second Apple-silicon Mac. Both backends are owed a full
custody-depth pass on real hardware before real-value custody.

A third-party audit is intended before any real-value custody. The bigger the amount, the more review it deserves — an independent
professional audit before anything substantial. But no audit makes a system
safe on its own: keep the agent's account holding only what the current
period needs, keep mandates tight and short-lived, and keep the owner key on
a separate device. Those limits hold even if a bug slips through.
