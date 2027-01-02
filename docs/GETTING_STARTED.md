# Getting started

## Quick start

**Get the code**, with the contracts' dependencies:

```sh
git clone --recurse-submodules https://github.com/postcryptum-research/agent-keys
cd agent-keys
```

Any platform, no hardware (software backend — dev/CI only):

```sh
cd signer && cargo test
cd ../mobile/owner-core && cargo test   # the core shared with the phone apps; outside the signer workspace
cd ../../signer
# end to end on a local anvil: the real CLI against EntryPoint, Kernel, our
# modules, a Safe, a paymaster, a fake bundler and an x402 server (software
# keys, so only in this test-only build)
cargo test -p agent-signer --features insecure-software-keys --test anvil_cli
cd ../contracts && forge test --evm-version osaka   # forge 1.8 or later: the P-256 precompile comes with Osaka
```

Linux with a TPM 2.0:

```sh
sudo apt install libtss2-dev libclang-dev
sudo usermod -aG tss "$USER"       # access to /dev/tpmrm0; re-login
cd signer
cargo test --features tpm -- --ignored
cargo run -p agent-signer --features tpm -- vector --backend tpm --message hello
```

The system `tpm2-tss` must be 4.1.5 or later, or 4.2.1 or later: thirteen
advisories were published from 2026-10-26 to 2026-11-04, some in the ESAPI
library the backend links ([`THIRD_PARTIES.md`](THIRD_PARTIES.md)).
`pkg-config --modversion tss2-esys` gives the installed version; a
distribution's package may carry the fixes under an older number, which its
security notices say.

The `vector` command prints a JSON `(digest, r, s, x, y)` record; the Solidity
tests verify every file under `contracts/test/vectors/` — signed inside an
Intel PTT, a Windows TPM, a TROPIC01, an Apple Secure Enclave and a YubiKey 5. Windows: [`docs/WINDOWS.md`](WINDOWS.md)
(free toolchain only); TROPIC01: `--features tropic01`, [`docs/TROPIC01.md`](TROPIC01.md);
YubiKey: `--features yubikey`, [`docs/YUBIKEY.md`](YUBIKEY.md).

## Run an agent account on Base Sepolia

The tool reads two files of this repository: the account's config, and the
modules' addresses on its chain, `contracts/deployments/84532.json` (`forge
script script/Deploy.s.sol` writes it; CREATE2 with salt 0, so they are the
same on every chain). So the repository is cloned here also where the tool
came from `cargo install`:

```sh
git clone https://github.com/postcryptum-research/agent-keys
cd agent-keys/signer
B=agent-signer    # as installed; built here with `cargo build -p agent-signer --features tpm`, it is target/debug/agent-signer
```

The `.env` stays outside the repository, and with a bundler it holds no key,
only two addresses:

```
BASE_SEPOLIA_RPC_URL=https://sepolia.base.org
BUNDLER_URL=https://public.pimlico.io/v2/84532/rpc
```

The first is Base's public endpoint, and any provider's will do; the second
is Pimlico's free one, which serves Base Sepolia. The bundler
puts each operation on chain from its own wallet and is repaid from the
account's balance, through the EntryPoint, within the mandate's budget: no
deposit has to be made first. To pay the
agent's gas in a token through another party's paymaster, add
`GAS_TOKEN_PAYMASTER` ([`FAQ.md`](FAQ.md)). `RPC_TIMEOUT_SECS` (120 by
default) is the most one request to the RPC or the bundler may take: an
endpoint that stops answering ends the command with an error instead of
hanging it. `TX_WAIT_SECS` (300 by default) is the most a command waits for
a transaction it sent from the gas wallet to be in a block. A node that
takes a transaction and does not mine it answers every request, so no
request's limit ends that wait; past this one the command ends with the
transaction's hash, the wallet and the nonce it carries, and says how to
read whether it landed and how to end it. A command that sends from a gas
wallet first asks the node for the wallet's count twice, in blocks and with
what the node holds unmined, and sends only where the two agree: while an
earlier transaction of that wallet is unmined it waits, and past the same
limit it is refused before anything is signed.

The account itself is described by its config, and
`signer/agent.quickstart.base-sepolia.json` is one to start from: two TPM
handles, a permission id, and a mandate that lets the agent call
`increment()` of the demo counter and nothing else, with 0.003 ETH for its
gas at no more than 0.2 gwei per gas, until 2028-01-01
([every field](AGENT_CONFIG.md)). An account's address follows from its two
keys and its first mandate, so the copy needs the owner key's public half
before the tool can name the address: `key create` prints it. The other
`agent.*.json` files of `signer/` are the project's own accounts, each with
its `account` pinned: with one of those `account status` shows that
account, and not yours.

```sh
A=agent.mine.json; E=../../.env        # the file with the two lines above

$B key create --handle 0x81010010      # owner key, stays in the TPM; prints its public half, x and y
$B key create --handle 0x81010011      # agent key, stays in the TPM
cp agent.quickstart.base-sepolia.json $A     # then put that x and y of the owner key in the copy's "ownerPublicKey"
$B account status --agent $A --env-file $E   # the address, before the account exists
# send some test ETH to that address from any wallet (0.001 is plenty): the account pays its own gas
$B demo           --agent $A --env-file $E   # the first operation creates the account, through the bundler
$B op send --agent $A --env-file $E --target 0x... --data 0x...   # anything the mandate allows
```

Two answers of the tool on the way. Where `key create` says that there is
no storage parent at `0x81000001`, as on a new virtual machine, the TPM
needs one made once: [`FAQ.md`](FAQ.md), question 1, "Create the keys".
And until the owner key's `x` and `y` are in the copy, `account status`
answers that `ownerPublicKey.x` is not 32 bytes of hex; pasted with one
digit wrong, they are no point of the curve, and the file is refused with
the field named before anything is read from the chain, since an account
created from a key nobody holds could never be recovered (#644). The
agent key's `x` and `y` pasted there, after the second `key create`, are
refused where the address would be derived, since the agent's key would
then be the account's root key (#647)
[V `anvil_cli`:
`the_quick_starts_config_creates_its_account_with_the_first_operation`
fills the config as above, sends its address 0.001 ETH and has the first
operation create the account at the mandate's ceiling price;
`a_config_key_that_is_no_point_of_the_curve_is_refused_before_the_chain_is_read`
has both refusals from a tool whose RPC nobody answers;
`the_agent_key_written_as_the_owners_is_refused_where_the_account_is_derived`
has the third, and `demo` sends nothing].

On 2026-12-26 these steps were followed on a new Ubuntu 26.04, with the
released 0.1.0-pre.5 from crates.io and a software TPM in the chip's place,
from the install line to the first operation. On Base Sepolia, transaction
`0xa77f4ce893dc8526c7655187f6730538a21f52cf1ccb0f82c436cbde0b532270`
(block 76885636, 15:29:56 UTC) created the account
`0xdC87Dd6bFBDd9233988906547171109f05b74470` through the public bundler and
moved the demo counter from 110 to 111. The account paid its gas,
4538710000000 wei of the 0.001 ETH sent to it, and `permission show --check`
then found the mandate on the chain equal to the config in every field
[V the chain, read through two public nodes; the tool's own output].

This, step by step, with the agent's key in a Secure Enclave:
[`SECURE_ENCLAVE.md`, section 14](SECURE_ENCLAVE.md#14-an-account-with-no-gas-wallet-a-public-bundler-2026-12-12).
An operation outside the mandate is refused in the bundler's simulation,
before the chip signs and before any gas is spent.

With `"ownerKeyOnly": true` in the config the account is created from the
owner's key alone, so its address does not depend on the mandate; then the
account is created first, by a plain call of the factory, and the owner
installs the first mandate before the agent's first operation. `account
create` sends that call from a gas wallet (below); any wallet can send the
same call, which `account init-data` prints as `initCode` (the factory's
address, then the call):

```sh
$B account create   --agent $A --env-file $E   # a plain call of the factory, from the gas wallet
$B permission add   --agent $A --env-file $E   # the owner's first operation, or from the phone
$B demo             --agent $A --env-file $E
```

### Without a bundler: a gas wallet

`agent-signer` can put operations on chain itself, from a gas wallet:
`GAS_WALLET_KEYFILE` in the `.env` names a file holding the hex key of a
small funded EOA. It is an ordinary hot wallet that holds gas money only and
is outside what agent-keys protects: keep a few dollars in it
([`FAQ.md`](FAQ.md#do-i-need-a-bundler-or-a-gas-wallet)). With no
`BUNDLER_URL`, operations go out from it, and `--bundler <url>` sends one
command through a bundler anyway. A few commands send a plain transaction
and need it whatever delivers the operations: `account fund`, `account
create`, and the paymaster's `deposit`, `sponsor` and `stake`.

```sh
$B account fund --agent $A --env-file $E --wei 2000000000000000   # from the gas wallet
```

`account fund` simulates the account's creation first (through the staked
factory where one is approved, as the first operation will make it, and
through Kernel's factory otherwise) and refuses to send ETH to an address
that could never be deployed. It reports the transfer as done only
when the chain says it ran: a transaction that was included and reverted is
an error that names it, and so it is for `paymaster deposit`, `sponsor` and
`stake` [V `anvil_cli.rs`
`a_transaction_included_and_reverted_is_not_reported_as_done`]. Operations
outside the mandate are rejected during simulation, before any gas is spent.

### Driving it, keys, and what the owner controls

For programs driving the CLI, `op send --json` prints one JSON line
(`account`, `userOpHash`, `nonce`, `tx`, `block`, `gasUsed`) and keeps progress
on stderr; `--nonce` reuses the nonce of an earlier attempt, so retrying the
same action can never execute it twice. A Safe transaction (`execTransaction`
calldata) needs `--safe-nonce <n>`: it goes out as a batch that asserts the
Safe's nonce on-chain first, so a replay reverts instead of running again.

Keys: the agent's operations never open the owner key — the config carries
the owner's public key (`ownerPublicKey`), and only root operations open the
key itself. Where to keep it is a custody decision
([`docs/KEY_POLICY.md`](KEY_POLICY.md)); on one chip, a TPM owner key can
be protected by a root-only secret (`key create --handle … --auth-file …`).
Security review: [`docs/AUDIT-2026-10-20.md`](AUDIT-2026-10-20.md).

Losing a key: the agent's is replaced by the owner (`permission rotate`); for
the owner's, a cold recovery key — e.g. an encrypted key file on a USB drive
(`key create --keyfile …`) installed with `owner add-recovery` — may take
root over and hand it to a new device (`owner recover`, `owner set-root
--retire … --not-a-phone`, or `--to-phone <label>` for a phone; either way
the new key must first show that it can sign), and can do nothing else, not
even sign a message. The config's `recoveryDelay` says whether it takes over
at once or after a delay that starts in the open (`owner recover --start`);
`agent-signer health` on a timer notices one that is not yours.
`key check` proves a key (or a key file's passphrase) still works without
sending anything. Devices and failure modes:
[`docs/OWNER_DEVICES.md`](OWNER_DEVICES.md),
[`docs/RESILIENCE.md`](RESILIENCE.md).

Gasless, and the owner's controls:

```sh
$B paymaster deposit --agent $A --env-file $E --wei 3000000000000000   # the sponsor's steps, from a gas wallet
$B paymaster sponsor --agent $A --env-file $E --budget 2000000000000000 --max-per-op 300000000000000   # gas budget and per-op cap, wei
$B demo --agent $A --env-file $E --sponsored           # chip signs, paymaster pays, bundler relays
$B paymaster stake --agent $A --env-file $E --wei 100000000000000000   # if a bundler's reputation rules require it

$B key create --handle 0x81010012 --pcrs 0,2,4,7       # a key sealed to the boot state
# in agent.json: pin "account", point "agent" at {"tpm": {"handle": "0x81010012", "pcrs": [0,2,4,7]}},
# give the new permission a fresh id — then, signed by the owner key (the two options say what
# is kept of the old permission's guardian and pauses: none here, since none was set):
$B permission rotate --agent $A --env-file $E --old-id 0x61676e74 --guardian none --paused none --sponsored
$B permission revoke --agent $A --env-file $E --id 0x61676e32          # when the agent is retired
# a schedule: one config per time window (own permissionId, policy.validAfter … validUntil,
# budget, allow-list), each installed alongside the others:
$B permission add --agent window-mon.json --env-file $E --sponsored

$B key create --tropic01 /dev/ttyACM0 --slot 1         # a key inside a TROPIC01 (--features tropic01)
# signer/agent.tropic01.base-sepolia.json: that key as the agent, a Safe in the mandate

# x402: a permission that may pay in USDC ("x402": true in policy.tokens), then
$B permission add --agent agent.x402.base-sepolia.json --env-file $E          # owner, once
$B x402 quote --agent agent.x402.base-sepolia.json --env-file $E <url>        # what the URL asks and whether this mandate could pay it; pays nothing
$B x402 fetch --agent agent.x402.base-sepolia.json --env-file $E <url>        # agent: pays on 402
$B x402 reclaim --agent agent.x402.base-sepolia.json --env-file $E --from-block <N>  # expired unused -> budget; N: the block x402 fetch printed
$B x402 payments --agent agent.x402.base-sepolia.json --env-file $E --from-block <N> # the account's payments from the chain, each with its state; --json or --csv
```
