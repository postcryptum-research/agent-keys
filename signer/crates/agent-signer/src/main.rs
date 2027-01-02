mod abi;
mod agent;
mod bundler;
mod chain;
mod decision;
mod channel;
mod hybrid;
use owner_core::kernel;
use owner_core::review::RENEWS;
mod keyfile;
mod attestation;
mod der;
mod gateway;
mod identity;
mod job;
mod mcp;
mod phone;
mod read;
mod recovery;
mod possession;
mod order;
mod review;
mod offer_receipt;
mod payments;
mod x402;

use std::path::{Path, PathBuf};

use alloy::primitives::{Address, Bytes, B256, U256};
use alloy::sol_types::SolCall;
use anyhow::{bail, Context, Result};
use clap::{Args, Parser, Subcommand, ValueEnum};
#[cfg(feature = "insecure-software-keys")]
use hw_signer::software::SoftwareSigner;
use hw_signer::{verify_p256, HardwareSigner, PublicKey, Signature};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::agent::{parse32, parse_hex_u32, AgentConfig};
use crate::chain::{Env, Session};

#[derive(Parser)]
#[command(
    name = "agent-signer",
    // the release's number and the commit the binary was built from (build.rs)
    version = concat!(env!("CARGO_PKG_VERSION"), " (", env!("AGENT_SIGNER_BUILT_FROM"), ")"),
    about = "Hardware-backed P-256 signer for ERC-4337 agent accounts"
)]
struct Cli {
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Clone, Copy, Debug, ValueEnum)]
enum Backend {
    /// In-memory key. Dev/CI only.
    Software,
    /// TPM 2.0 via tss-esapi (build with `--features tpm`).
    Tpm,
    /// Apple Secure Enclave, an existing key by label (macOS, `--features secure-enclave`).
    Enclave,
    /// Windows TPM through CNG, an existing key by name (`--features windows-tpm`).
    Cng,
    /// TROPIC01 over its USB DevKit: `--label <serial port> --slot <n>` (`--features tropic01`).
    Tropic01,
    /// YubiKey 5 PIV, an existing key by slot: `--label 9c` (`--features yubikey`); asks the PIN.
    Yubikey,
}

#[derive(Args)]
struct AgentArgs {
    /// Agent account config (keys, mandate, deployments).
    #[arg(long)]
    agent: PathBuf,
    /// Optional .env with BASE_SEPOLIA_RPC_URL, GAS_WALLET_KEYFILE, BUNDLER_URL, GAS_TOKEN_PAYMASTER,
    /// RPC_TIMEOUT_SECS (the most one RPC or bundler request may take; 120 by default) and
    /// TX_WAIT_SECS (the most a transaction sent from the gas wallet is waited for; 300 by default).
    #[arg(long)]
    env_file: Option<PathBuf>,
    /// Deliver operations through this ERC-4337 bundler RPC instead of our
    /// own handleOps (overrides BUNDLER_URL).
    #[arg(long)]
    bundler: Option<String>,
    #[command(flatten)]
    phone: PhoneSessionArgs,
}

/// The phone owner's LAN session (docs/MOBILE_OWNER_DESIGN.md §3.3).
#[derive(Args, Clone)]
struct PhoneSessionArgs {
    /// Phone owner: the address (and port) the one-shot LAN session binds to.
    /// Default: the default-route interface, an ephemeral port.
    #[arg(long)]
    listen: Option<std::net::SocketAddr>,
    /// Phone owner: the address the QR names for the session, where the
    /// phone does not reach the one --listen binds and a link carries its
    /// connection there. Through the USB debugging link it is an address of
    /// the phone's own (docs/PHONE_SESSION.md). The port is --listen's.
    #[arg(long, requires = "listen")]
    phone_host: Option<std::net::IpAddr>,
    /// Phone owner: seconds to wait for the phone's answer.
    #[arg(long, default_value_t = 120)]
    phone_timeout: u64,
    /// Phone owner: also write the QR's URI to this file (for tests and
    /// automation; the terminal shows the QR itself). Also read from
    /// TPMSIGN_PHONE_QR_FILE.
    #[arg(long)]
    phone_qr_file: Option<PathBuf>,
    /// Phone owner: draw the QR for a terminal with a light background (the
    /// default suits a dark one, and inverted many scanners do not read it).
    /// Also TPMSIGN_QR_LIGHT=1.
    #[arg(long)]
    qr_light: bool,
}

impl PhoneSessionArgs {
    fn configure(&self) {
        phone::configure(phone::PhoneOptions {
            listen: self.listen,
            phone_host: self.phone_host,
            timeout: std::time::Duration::from_secs(self.phone_timeout),
            qr_file: self.phone_qr_file.clone().or_else(|| std::env::var_os("TPMSIGN_PHONE_QR_FILE").map(PathBuf::from)),
            qr_light: self.qr_light || std::env::var("TPMSIGN_QR_LIGHT").is_ok_and(|v| !v.is_empty() && v != "0"),
        });
    }
}

#[derive(Subcommand)]
enum Cmd {
    /// Sign `message` with a fresh key and print a JSON test vector
    /// (digest, r, s, x, y) consumed by the Solidity tests.
    Vector {
        #[arg(long)]
        message: String,
        #[arg(long, value_enum, default_value_t = Backend::Software)]
        backend: Backend,
        /// TPM storage parent for the new key (persistent handle, hex).
        #[arg(long, default_value = "0x81000001", value_parser = parse_hex_u32)]
        parent: u32,
        /// Secure Enclave / CNG: key label or name; TROPIC01: serial port.
        #[arg(long)]
        label: Option<String>,
        /// TROPIC01: ECC key slot.
        #[arg(long, default_value_t = 0)]
        slot: u16,
    },
    /// Verify a JSON test vector off-chain with the `p256` crate.
    Verify {
        #[arg(long)]
        file: PathBuf,
    },
    /// Manage keys that live in the TPM.
    Key {
        #[command(subcommand)]
        cmd: KeyCmd,
    },
    /// The agent's smart account.
    Account {
        #[command(subcommand)]
        cmd: AccountCmd,
    },
    /// Send an operation from the agent account.
    Op {
        #[command(subcommand)]
        cmd: OpCmd,
    },
    /// The whitelist paymaster that can pay the account's gas.
    Paymaster {
        #[command(subcommand)]
        cmd: PaymasterCmd,
    },
    /// The owner side: root validator and the cold recovery key.
    Owner {
        #[command(subcommand)]
        cmd: OwnerCmd,
    },
    /// The agent permission, controlled by the owner key.
    Permission {
        #[command(subcommand)]
        cmd: PermissionCmd,
    },
    /// Pay for HTTP resources with x402, within the mandate's token limits.
    X402 {
        #[command(subcommand)]
        cmd: X402Cmd,
    },
    /// Place orders at a trading venue, within the mandate's terms.
    Order {
        #[command(subcommand)]
        cmd: OrderCmd,
    },
    /// Transfers at Circle's Gateway, within the mandate's routes.
    Gateway {
        #[command(subcommand)]
        cmd: GatewayCmd,
    },
    /// Work paid through a job escrow (ERC-8183, a draft), with the providers
    /// and the evaluators the owner listed (docs/JOB_ESCROW.md).
    Job {
        #[command(subcommand)]
        cmd: JobCmd,
    },
    /// x402's payment channels (`batch-settlement`): an amount paid in once
    /// for one of the owner's sellers, and a signature a request after that
    /// (docs/X402_CHANNELS.md).
    Channel {
        #[command(subcommand)]
        cmd: ChannelCmd,
    },
    /// The account in an ERC-8004 identity registry (Trustless Agents, a
    /// draft): registered as its own agent's wallet, with a registration
    /// file that names the mandate.
    Identity {
        #[command(subcommand)]
        cmd: IdentityCmd,
    },
    /// Read the chain for what needs the owner: a recovery that was started,
    /// a key that is not the expected one, a mandate that has ended, is
    /// paused, is not as the config says or holds an entry the config does
    /// not say. Opens no key and signs nothing, so it can run on a
    /// timer on the agent's machine (docs/RESILIENCE.md). Exits with 0 when
    /// nothing needs the owner, 2 when something does, 1 when the check could
    /// not be made.
    Health {
        #[command(flatten)]
        agent: AgentArgs,
        /// The owner key's fingerprint, as `owner status` or the phone shows
        /// it. Without it: the config's, where the owner key is a phone's.
        #[arg(long)]
        owner_key: Option<String>,
        /// The recovery key's fingerprint, as `key show --keyfile` shows it.
        #[arg(long)]
        recovery_key: Option<String>,
        /// Read the mandate's install from the policy's logs from this block
        /// on, as `permission show --installed --from-block` does: for an RPC
        /// that does not answer for the chain's earlier state.
        #[arg(long)]
        from_block: Option<u64>,
    },
    /// Demo: the agent increments the deployed counter.
    Demo {
        #[command(flatten)]
        agent: AgentArgs,
        /// Let the paymaster pay instead of the account.
        #[arg(long)]
        sponsored: bool,
    },
    /// Serve the agent's own tools to an AI agent's framework over MCP, on
    /// standard input and output (docs/MCP_SERVER.md). No owner tool is
    /// served, and no listening port is opened.
    Mcp {
        /// Agent account config, read once when the server starts and kept
        /// for its life (a change needs a restart): no tool takes a path.
        #[arg(long)]
        agent: PathBuf,
        /// Optional .env with the RPC URL and the gas wallet or bundler, as for the other commands.
        #[arg(long)]
        env_file: Option<PathBuf>,
        /// The most one `send_call` may carry as its value, in wei. A call
        /// above it is refused before it is signed, whatever the model asks.
        /// Without the flag: AGENT_SIGNER_MCP_MAX_WEI, unless it is empty.
        #[arg(long)]
        max_wei: Option<String>,
        /// The most one `pay_x402` may pay in a token, `<token>:<amount>` in
        /// the token's smallest units (1000000 is 1 USDC). One per token,
        /// repeatable. When given, a payment in a token it does not name is
        /// refused. Without the flag: AGENT_SIGNER_MCP_MAX_PAYMENT, the
        /// entries comma-separated, unless it is empty.
        #[arg(long = "max-payment")]
        max_payments: Vec<String>,
        /// Seconds each request of `pay_x402` may take, its body included;
        /// past them the tool returns the timeout as its error.
        #[arg(long, default_value_t = 30, value_parser = clap::value_parser!(u64).range(1..))]
        fetch_timeout: u64,
        /// Let `pay_x402` reach addresses that are not public: loopback,
        /// private networks, link-local (a cloud's metadata service). Off by
        /// default, since the model names the URL.
        #[arg(long)]
        allow_private_urls: bool,
        /// Append one JSON line of each `pay_x402` payment to this file, as
        /// `x402 fetch --record` does. Opened when the server starts, so a
        /// path that cannot be written stops it there, and again before
        /// each payment's registration. No tool names or reads the file.
        #[arg(long)]
        x402_record: Option<PathBuf>,
    },
}

#[derive(Subcommand)]
enum OrderCmd {
    /// Register a sell order under the mandate, sign it with the agent key
    /// and print it as the venue's order book takes it. Sends it nowhere.
    Sell {
        #[command(flatten)]
        agent: AgentArgs,
        /// The venue's decoder, when the config has several venues.
        #[arg(long)]
        venue: Option<Address>,
        /// The token sold and the token bought.
        #[arg(long)]
        sell: Address,
        #[arg(long)]
        buy: Address,
        /// Base units sold: all of it or nothing.
        #[arg(long)]
        sell_amount: String,
        /// The least base units to receive for it.
        #[arg(long)]
        buy_amount: String,
        /// How long the order lives, seconds from the chain's latest block.
        #[arg(long, default_value_t = 600)]
        valid_for: u32,
        /// Let the paymaster pay the registration's gas.
        #[arg(long)]
        sponsored: bool,
    },
    /// Swap at a router under the mandate (a venue of kind `uniswap`): one
    /// operation that registers the swap and makes it. What is bought comes
    /// to the account; it reverts if the pool pays less than --buy-amount.
    Swap {
        #[command(flatten)]
        agent: AgentArgs,
        /// The venue's decoder, when the config has several venues.
        #[arg(long)]
        venue: Option<Address>,
        /// The token sold and the token bought.
        #[arg(long)]
        sell: Address,
        #[arg(long)]
        buy: Address,
        /// Base units sold, exactly.
        #[arg(long)]
        sell_amount: String,
        /// The least base units to receive for it: no lower than the
        /// mandate's lowest price, and as close to the market as the agent
        /// dares, since a pool pays what it pays down to this.
        #[arg(long)]
        buy_amount: String,
        /// The fee tier of the pool to swap in, in hundredths of a basis
        /// point: 500 is 0.05%, 3000 is 0.3%, 10000 is 1%.
        #[arg(long, default_value_t = 3000)]
        fee: u32,
        /// Let the paymaster pay the gas.
        #[arg(long)]
        sponsored: bool,
    },
    /// Make a call at a venue of rules (kind `rules`): one operation that
    /// registers the call and makes it at the venue's contract. The venue's
    /// decoder holds every argument to the owner's rule for it.
    Call {
        #[command(flatten)]
        agent: AgentArgs,
        /// The venue's decoder, when the config has several venues.
        #[arg(long)]
        venue: Option<Address>,
        /// The call's calldata, 0x hex: the selector and the arguments.
        #[arg(long)]
        data: Bytes,
        /// An allowance of a token the call pulls and its rules do not
        /// charge (a liquidity position's second token),
        /// `<token>:<spender>:<amount>` in the token's smallest units: the
        /// operation opens it before the call and takes it back after. The
        /// mandate must limit the token and let the agent approve it; the
        /// amount is charged under that token's limit. Repeatable.
        #[arg(long = "allow")]
        allowances: Vec<String>,
        /// Let the paymaster pay the gas.
        #[arg(long)]
        sponsored: bool,
        /// Use this EntryPoint nonce (as printed in `nonce` of an earlier
        /// attempt) instead of the next free one: retrying the same call
        /// can then never make it twice (see `op send --nonce`).
        #[arg(long)]
        nonce: Option<String>,
    },
    /// The account's signature for an order registered earlier (a bid at
    /// Seaport, a Gateway intent): the decoder gives its digest, the policy
    /// must hold it registered and not ended, and the account must vouch for
    /// it. Prints the digest and the signature; sends nothing.
    Vouch {
        #[command(flatten)]
        agent: AgentArgs,
        /// The venue's decoder, when the config has several venues.
        #[arg(long)]
        venue: Option<Address>,
        /// The order as registered, 0x hex: the bytes `orderRegister` carried.
        #[arg(long)]
        order: Bytes,
    },
    /// The `appData` of a CoW Swap venue's orders (#670): builds the document
    /// for an application's code and, where given, a partner fee, in the one
    /// form CoW's own library writes, and prints it with its hash, the two
    /// values the config's venue takes (`appData`, `appDataDocument`). With
    /// --register it hands the document to an order book and reads it back.
    /// It reads no config and no chain, and signs nothing.
    AppData {
        /// The application's code: the name CoW's order book files the
        /// orders under.
        #[arg(long)]
        app_code: String,
        /// A partner fee, in basis points of each order's volume (1 to
        /// 9999; 50 is 0.5%). With --partner-fee-recipient.
        #[arg(long)]
        partner_fee_bps: Option<u64>,
        /// The address the partner fee is paid to.
        #[arg(long)]
        partner_fee_recipient: Option<Address>,
        /// Hand the document to the CoW order book at this address and read
        /// it back, for instance https://api.cow.fi/sepolia. The document is
        /// public from then on.
        #[arg(long, value_name = "ORDER_BOOK_URL")]
        register: Option<String>,
        /// Seconds each request to the order book may take.
        #[arg(long, default_value_t = 30, value_parser = clap::value_parser!(u64).range(1..))]
        timeout: u64,
    },
}

/// Circle's Gateway API, and the timeout of each request to it.
#[derive(Args)]
struct GatewayApi {
    /// Circle's Gateway API (no key).
    #[arg(long, default_value = gateway::TESTNET_API)]
    api: String,
    /// Seconds each request to it may take.
    #[arg(long, default_value_t = 60, value_parser = clap::value_parser!(u64).range(1..))]
    timeout: u64,
}

#[derive(Subcommand)]
enum IdentityCmd {
    /// The owner's step: the account registers itself in the identity
    /// registry, as a root operation signed by the owner's key. The registry
    /// gives the agent's token to its caller and sets the caller as the
    /// agent's wallet, so both are the account from the first transaction.
    /// Prints the agent's id and what the registry holds for it.
    Register {
        #[command(flatten)]
        agent: AgentArgs,
        /// The identity registry. Without it, the one this build knows on
        /// the chain (the test networks of this repository's deployments).
        #[arg(long)]
        registry: Option<Address>,
        /// The agent's URI, where its registration file is. Without it the
        /// agent is registered with none, and `identity uri` sets it once
        /// the file names the agent's id.
        #[arg(long)]
        uri: Option<String>,
        /// Let the paymaster pay the gas.
        #[arg(long)]
        sponsored: bool,
        /// Print the account and the calldata instead of sending them.
        #[arg(long)]
        dry_run: bool,
    },
    /// The owner's step: set the URI of the account's agent, as a root
    /// operation signed by the owner's key.
    Uri {
        #[command(flatten)]
        agent: AgentArgs,
        /// The identity registry, as for `identity register`.
        #[arg(long)]
        registry: Option<Address>,
        /// The agent's id in the registry.
        #[arg(long)]
        agent_id: u64,
        /// The URI: where the registration file is served (https, ipfs).
        #[arg(long)]
        uri: Option<String>,
        /// The registration file itself, set as a `data:` URI: the registry
        /// then holds the file, at the cost of its bytes in storage.
        #[arg(long)]
        file: Option<PathBuf>,
        /// Let the paymaster pay the gas.
        #[arg(long)]
        sponsored: bool,
        /// Print the account and the calldata instead of sending them.
        #[arg(long)]
        dry_run: bool,
    },
    /// Write the agent's registration file (ERC-8004): the standard's fields,
    /// whether the mandate lets the agent pay by x402, and under `services`
    /// the entry `agent-keys-mandate` with the chain, the account, the
    /// permission's id and the policy, which `permission read` takes
    /// (read-only).
    File {
        #[command(flatten)]
        agent: AgentArgs,
        /// The identity registry the agent is registered in: with
        /// `--agent-id`, the file's `registrations` entry.
        #[arg(long)]
        registry: Option<Address>,
        /// The agent's id in that registry.
        #[arg(long)]
        agent_id: Option<u64>,
        /// The agent's name.
        #[arg(long)]
        name: String,
        /// What the agent does, in a sentence or a few.
        #[arg(long)]
        description: String,
        /// The URL of the agent's image.
        #[arg(long)]
        image: Option<String>,
        /// A service of the agent as a JSON object with a `name` and an
        /// `endpoint`, as the standard's `services` holds it, for example
        /// '{"name":"MCP","endpoint":"https://example.com/mcp","version":"2025-06-18"}'.
        /// May be given several times.
        #[arg(long)]
        service: Vec<String>,
        /// Write the file here in place of printing it.
        #[arg(long)]
        out: Option<PathBuf>,
    },
    /// For an agent whose token another address holds: the owner's signature
    /// that binds this account as the agent's wallet (`setAgentWallet`).
    /// What is signed is shown first: the agent, this account, the token's
    /// owner and the deadline. Prints the signature and the call the token's
    /// owner sends. Needs an owner key this machine holds.
    Wallet {
        #[command(flatten)]
        agent: AgentArgs,
        /// The identity registry, as for `identity register`.
        #[arg(long)]
        registry: Option<Address>,
        /// The agent's id in the registry.
        #[arg(long)]
        agent_id: u64,
        /// The binding's last second, as a Unix time. The registry takes one
        /// at most 300 seconds ahead; without it, 240 seconds after the
        /// chain's time.
        #[arg(long)]
        deadline: Option<u64>,
    },
    /// Say of another agent what an x402 payment to it was worth, in
    /// ERC-8004's reputation registry (`giveFeedback`): an operation of the
    /// agent's key, which the mandate has to allow. The payment is one of
    /// this account's that the token says is settled, to the address the
    /// identity registry holds as that agent's wallet; the feedback file
    /// names its transaction as the proof of payment, and the call carries
    /// the file, or its URI, and the file's hash.
    Feedback {
        #[command(flatten)]
        agent: AgentArgs,
        /// The identity registry, as for `identity register`.
        #[arg(long)]
        registry: Option<Address>,
        /// The reputation registry (default: the one this build knows beside
        /// the identity registry of the config's chain).
        #[arg(long)]
        reputation: Option<Address>,
        /// The id of the agent the feedback is about.
        #[arg(long)]
        agent_id: u64,
        /// The nonce of the payment, as `x402 payments` lists it.
        #[arg(long)]
        payment: B256,
        /// The value, a whole number that `--decimals` places the point in:
        /// 87 for a rating of 87, 9977 with `--decimals 2` for 99.77.
        #[arg(long, allow_negative_numbers = true)]
        value: i128,
        /// How many of the value's digits are after the point, 0 to 18.
        #[arg(long, default_value_t = 0)]
        decimals: u8,
        /// What the value measures, as the standard's examples name it
        /// (`starred`, `successRate`, `responseTime`).
        #[arg(long, default_value = "")]
        tag1: String,
        #[arg(long, default_value = "")]
        tag2: String,
        /// The endpoint of the agent that was used.
        #[arg(long, default_value = "")]
        endpoint: String,
        /// Look for the payment from this block (default: the last 50,000
        /// blocks).
        #[arg(long)]
        from_block: Option<u64>,
        /// Where the feedback file will be found: the call then carries this
        /// URI and the file's hash, and `--out` writes the file to put
        /// there. Without it the call carries the file itself.
        #[arg(long, requires = "out")]
        uri: Option<String>,
        /// Write the feedback file here, byte for byte as it was hashed.
        #[arg(long)]
        out: Option<PathBuf>,
        #[arg(long)]
        sponsored: bool,
        /// Print the file's hash and the operation's calldata; send nothing.
        #[arg(long)]
        dry_run: bool,
    },
}

#[derive(Subcommand)]
enum ChannelCmd {
    /// Request a URL; where it asks a price it takes through a channel, pay
    /// from the channel with that seller and send the request again. The
    /// body goes to stdout. What was signed and charged is kept in
    /// `<config>.channels.json` beside the config.
    Pay {
        #[command(flatten)]
        agent: AgentArgs,
        /// The resource: an https URL (http for an address of this machine alone).
        url: String,
        /// The venue's decoder, when the config has several venues.
        #[arg(long)]
        venue: Option<Address>,
        /// The request's method, as `x402 fetch` takes it.
        #[arg(long)]
        method: Option<String>,
        /// The request's body, JSON, as `x402 fetch` takes it.
        #[arg(long, conflicts_with = "data_file")]
        data: Option<String>,
        /// The body from a file, as --data.
        #[arg(long)]
        data_file: Option<PathBuf>,
        /// Pay this option of the server's list (its `accepts`, counted from 0) or nothing.
        #[arg(long)]
        option: Option<usize>,
        /// Pay no more than this many base units for the request.
        #[arg(long)]
        max_amount: Option<u128>,
        /// What to pay in, in the token's base units, where the channel has no
        /// room for the request or there is none yet. It is charged to the
        /// token's budget whole and at once. Without it such a request is refused.
        #[arg(long)]
        deposit: Option<u128>,
        /// Let the paymaster pay a deposit's gas.
        #[arg(long)]
        sponsored: bool,
        /// Seconds each request may take, its body included.
        #[arg(long, default_value_t = 120, value_parser = clap::value_parser!(u64).range(1..))]
        timeout: u64,
    },
    /// Each channel of this account: what the escrow holds and what was
    /// claimed, charged and signed (read-only).
    Show {
        #[command(flatten)]
        agent: AgentArgs,
        #[arg(long)]
        venue: Option<Address>,
        /// Look on the chain too, from this block: channels that are not in the state file.
        #[arg(long)]
        from_block: Option<u64>,
    },
    /// Take back what no seller claimed: once to ask for it, and again after
    /// the channel's delay to bring it. The tokens return to the account, and
    /// nothing returns to the budget. While it waits the seller serves
    /// nothing more from the channel and may still claim what it holds vouchers for.
    Withdraw {
        #[command(flatten)]
        agent: AgentArgs,
        #[arg(long)]
        venue: Option<Address>,
        /// The channel, where there are several.
        #[arg(long)]
        channel: Option<B256>,
        /// How much to ask back. Default: all but what vouchers already given may claim.
        #[arg(long)]
        amount: Option<u128>,
        /// Look for the channel on the chain too, from this block.
        #[arg(long)]
        from_block: Option<u64>,
        /// Signed by the owner key, for a channel whose mandate is gone.
        #[arg(long)]
        as_owner: bool,
        /// Let the paymaster pay the gas.
        #[arg(long)]
        sponsored: bool,
    },
}

#[derive(Subcommand)]
enum JobCmd {
    /// Open a job, with this account as its client: one operation that
    /// registers the call and makes it. Pays nothing. The provider then sets
    /// its price at the escrow, and `job fund` pays it in.
    Open {
        #[command(flatten)]
        agent: AgentArgs,
        /// The venue's decoder, when the config has several venues.
        #[arg(long)]
        venue: Option<Address>,
        /// Who is to do the work and be paid for it: one of the mandate's providers.
        #[arg(long)]
        provider: Address,
        /// Who decides whether the work is done, which pays the provider:
        /// one of the mandate's evaluators, and not the provider.
        #[arg(long)]
        evaluator: Address,
        /// Seconds until the job ends, 360 or more and within the venue's
        /// `maxLife`: the escrow wants more than 300 left in the block the
        /// operation lands in. What is in escrow then can be taken back.
        #[arg(long)]
        valid_for: u32,
        /// What is to be done. It is stored at the escrow, for anyone to read.
        #[arg(long)]
        description: String,
        /// Let the paymaster pay the gas.
        #[arg(long)]
        sponsored: bool,
        /// Use this EntryPoint nonce (as printed in `nonce` of an earlier
        /// attempt) instead of the next free one: retrying can then never
        /// open the job twice (see `op send --nonce`).
        #[arg(long)]
        nonce: Option<String>,
    },
    /// Pay the price of an open job of this account into the escrow, out of
    /// the token's budget. Refused where the provider asks for anything but
    /// the --amount agreed, or the mandate does not list the job's provider
    /// and evaluator.
    Fund {
        #[command(flatten)]
        agent: AgentArgs,
        #[arg(long)]
        venue: Option<Address>,
        /// The job's number, as `job open` printed it.
        job: String,
        /// The price agreed with the provider, in the token's base units.
        #[arg(long)]
        amount: String,
        /// Let the paymaster pay the gas.
        #[arg(long)]
        sponsored: bool,
        /// Use this EntryPoint nonce, as for `job open`.
        #[arg(long)]
        nonce: Option<String>,
    },
    /// Take back what this account paid in for a job that has ended without
    /// its evaluator's word. The policy asks the escrow and gives back the
    /// charge of what came: to the token's total always, to its budget where
    /// the job was paid in the current period. Without `venueReclaim` in the
    /// mandate, or for a job it did not pay, the tokens return alone.
    Refund {
        #[command(flatten)]
        agent: AgentArgs,
        #[arg(long)]
        venue: Option<Address>,
        /// The job's number.
        job: String,
        /// Let the paymaster pay the gas.
        #[arg(long)]
        sponsored: bool,
    },
    /// A job as the escrow holds it: its state, its price, whose it is, and
    /// whether the mandate lists its provider and its evaluator (read-only).
    Show {
        #[command(flatten)]
        agent: AgentArgs,
        #[arg(long)]
        venue: Option<Address>,
        /// The job's number.
        job: String,
    },
}

#[derive(Subcommand)]
enum GatewayCmd {
    /// Deposit a route's token into Circle's Gateway wallet on this chain:
    /// one operation that registers the deposit and makes it. Not charged;
    /// the owner's allowance to the wallet bounds it.
    Deposit {
        #[command(flatten)]
        agent: AgentArgs,
        /// The venue's decoder, when the config has several venues.
        #[arg(long)]
        venue: Option<Address>,
        /// The token, when the routes spend several.
        #[arg(long)]
        token: Option<Address>,
        /// Base units deposited.
        amount: String,
        #[arg(long)]
        sponsored: bool,
    },
    /// Transfer along one of the mandate's routes: register the burn intent
    /// (charged its amount and fee cap), sign it as the account, and ask
    /// Circle's API for the attestation, which must carry exactly that
    /// intent. Prints the attestation and its spec hash for `gateway mint`.
    Transfer {
        #[command(flatten)]
        agent: AgentArgs,
        #[command(flatten)]
        circle: GatewayApi,
        /// The venue's decoder, when the config has several venues.
        #[arg(long)]
        venue: Option<Address>,
        /// The token spent here, when the routes to the domain spend several.
        #[arg(long)]
        token: Option<Address>,
        /// Circle's domain of the destination (0 Sepolia, 3 Arbitrum Sepolia, 6 Base Sepolia, 26 Arc testnet).
        #[arg(long)]
        to_domain: u32,
        /// The recipient there: the account itself by default, or a route's recipient.
        #[arg(long)]
        to: Option<Address>,
        /// Base units sent.
        #[arg(long)]
        amount: String,
        /// The most fee Circle may take, base units, within the route's cap.
        /// Without it, the fee of Circle's estimate.
        #[arg(long)]
        max_fee: Option<String>,
        /// Seconds the account vouches for the intent, within the venue's
        /// `maxLife`: Circle asks the account once, within them.
        #[arg(long, default_value_t = 900)]
        vouch_for: u32,
        /// Build the intent and the request, ask the decoder and print them:
        /// nothing is registered, signed or sent.
        #[arg(long)]
        dry_run: bool,
        #[arg(long)]
        sponsored: bool,
    },
    /// Mint on the destination what an attestation carries, as the agent's
    /// operation there (the config is the destination's): only the
    /// attestation of the spec hash `gateway transfer` printed.
    Mint {
        #[command(flatten)]
        agent: AgentArgs,
        /// The attestation, 0x hex.
        #[arg(long)]
        attestation: Bytes,
        /// Circle's signature of it, 0x hex.
        #[arg(long)]
        signature: Bytes,
        /// The transfer spec hash `gateway transfer` printed.
        #[arg(long)]
        spec_hash: alloy::primitives::B256,
        #[arg(long)]
        sponsored: bool,
    },
    /// The account's balance in Circle's Gateway wallet on this chain, as
    /// the wallet holds it and as Circle's API counts it.
    Balance {
        #[command(flatten)]
        agent: AgentArgs,
        #[command(flatten)]
        circle: GatewayApi,
        #[arg(long)]
        venue: Option<Address>,
    },
    /// Circle's record of a transfer, and whether this chain's wallet burned its intents.
    Status {
        #[command(flatten)]
        agent: AgentArgs,
        #[command(flatten)]
        circle: GatewayApi,
        #[arg(long)]
        venue: Option<Address>,
        /// The transfer's id, as `gateway transfer` printed it.
        #[arg(long)]
        id: String,
    },
}

#[derive(Subcommand)]
enum X402Cmd {
    /// Request a URL; on 402, pay the cheapest option the account can pay
    /// (or the one --option names): register an authorization under the
    /// mandate, sign it with the agent key and send the same request again
    /// with the payment.
    Fetch {
        #[command(flatten)]
        agent: AgentArgs,
        /// The resource: an https URL (http for an address of this machine alone).
        url: String,
        /// The request's method: GET, POST, PUT, PATCH or DELETE. GET by
        /// default, POST with a body.
        #[arg(long)]
        method: Option<String>,
        /// The request's body, JSON, sent as application/json with both
        /// requests: the first and the paid one.
        #[arg(long, conflicts_with = "data_file")]
        data: Option<String>,
        /// The body from a file, as --data.
        #[arg(long)]
        data_file: Option<PathBuf>,
        /// Pay this option of the server's list (its `accepts`, counted from
        /// 0) or nothing. Without it, the cheapest option the account can
        /// pay within the token's maxPerOp in the config and --max-amount;
        /// each one it cannot pay is passed over with its reason.
        #[arg(long)]
        option: Option<usize>,
        /// Pay no more than this many base units (on top of the mandate's
        /// own per-op cap): a dearer option is passed over.
        #[arg(long)]
        max_amount: Option<String>,
        /// Let the paymaster pay the registration's gas.
        #[arg(long)]
        sponsored: bool,
        /// Seconds each of the two requests may take, its body included. The
        /// paid retry waits for the facilitator's settlement on chain, hence a
        /// longer default than the MCP server's.
        #[arg(long, default_value_t = 120, value_parser = clap::value_parser!(u64).range(1..))]
        timeout: u64,
        /// Append one JSON line of the payment to this file: what was asked
        /// and paid, its registration, the server's settlement, what the
        /// token said, and the seller's signed offer and receipt with who
        /// signed each. The file is opened before anything is registered
        /// (created for its owner alone where it is not there): no payment
        /// is made where the file cannot be opened. A line that cannot be
        /// written after the payment is printed.
        #[arg(long)]
        record: Option<PathBuf>,
    },
    /// Ask what a URL costs, without paying (#668): the first request only.
    /// Prints each payment option the server lists and whether this mandate
    /// could pay it: the token, the payee and the amount, or the reason it
    /// could not, with the owner's command for a seller off the payee list.
    /// Judged as `x402 fetch` judges before it registers anything; the
    /// budget is not looked at. Nothing is registered, signed or paid.
    Quote {
        #[command(flatten)]
        agent: AgentArgs,
        /// The resource: an https URL (http for an address of this machine alone).
        url: String,
        /// The request's method, as `x402 fetch` takes it.
        #[arg(long)]
        method: Option<String>,
        /// The request's body, JSON, as `x402 fetch` takes it.
        #[arg(long, conflicts_with = "data_file")]
        data: Option<String>,
        /// The body from a file, as --data.
        #[arg(long)]
        data_file: Option<PathBuf>,
        /// Judge the options as `x402 fetch --max-amount` would: a dearer
        /// one is not payable.
        #[arg(long)]
        max_amount: Option<String>,
        /// Seconds the request may take, its body included.
        #[arg(long, default_value_t = 120, value_parser = clap::value_parser!(u64).range(1..))]
        timeout: u64,
        /// One JSON object: the answer's status, each option as the server
        /// listed it, whether it is payable and why not, and the option
        /// `x402 fetch` would pay.
        #[arg(long)]
        json: bool,
    },
    /// Return to the budget the authorizations that expired unused.
    Reclaim {
        #[command(flatten)]
        agent: AgentArgs,
        /// Look for registrations from this block, the one `x402 fetch` printed
        /// (default: the last 50,000 blocks).
        #[arg(long)]
        from_block: Option<u64>,
        #[arg(long)]
        sponsored: bool,
    },
    /// List the account's x402 registrations from the chain, each with what
    /// became of it: settled, cancelled, reclaimed, booked, expired or not
    /// booked. Reads the chain and sends nothing. The sums by token and
    /// state and the blocks looked at come after the list.
    Payments {
        #[command(flatten)]
        agent: AgentArgs,
        /// Look for registrations from this block (default: the last 50,000
        /// blocks).
        #[arg(long)]
        from_block: Option<u64>,
        /// One JSON object: the payments, the sums, the blocks looked at.
        #[arg(long, conflicts_with = "csv")]
        json: bool,
        /// Comma-separated values, a header and then a row for each
        /// registration; the sums and the blocks looked at go to stderr.
        #[arg(long)]
        csv: bool,
        /// Join each payment with its line of this file, written by
        /// `x402 fetch --record`, by token and nonce: the URL asked, the
        /// payment's id, who signed the receipt.
        #[arg(long)]
        record: Option<PathBuf>,
    },
}

#[derive(Subcommand)]
enum PermissionCmd {
    /// Remove permission `id` (root operation signed by the owner key).
    Revoke {
        #[command(flatten)]
        agent: AgentArgs,
        /// 4-byte hex permission id to remove.
        #[arg(long)]
        id: String,
        /// The config the permission was installed from, when this one no
        /// longer holds its venue's terms: its allowances are taken back.
        #[arg(long)]
        old_config: Option<PathBuf>,
        /// Look for the permission's install in the policy's logs from this
        /// block on, as `permission show --installed --from-block` does: the
        /// venues and the paymasters whose allowances are taken back are
        /// read from it.
        #[arg(long)]
        from_block: Option<u64>,
        /// Go on where the transaction that installed the permission cannot
        /// be read. Its venues and its paymasters are listed there and
        /// nowhere else on chain, so without this the revocation is refused.
        /// With it the allowances to the venues and the paymasters that this
        /// config, `--old-config` and the deployments file name are taken
        /// back, and one to any other is left standing. Its earlier name,
        /// `--leave-paymaster-allowances`, is still taken.
        #[arg(long, alias = "leave-paymaster-allowances")]
        leave_unread_allowances: bool,
        /// Let the paymaster pay the gas.
        #[arg(long)]
        sponsored: bool,
        /// Print the account and the calldata instead of sending them.
        #[arg(long)]
        dry_run: bool,
    },
    /// Show what the chain enforces for the config's permission, field by
    /// field next to the config (read-only).
    Show {
        #[command(flatten)]
        agent: AgentArgs,
        /// Exit with 2 when the chain and the config differ: a `DIFF` line, or
        /// a permission that is not installed. Without it the exit code says
        /// only that the chain was read; an error, the chain not read among
        /// them, is 1 either way.
        #[arg(long)]
        check: bool,
        /// Also list the entries the permission was installed with, read from
        /// the transaction that installed it, each read back from the chain:
        /// what is allowed on chain and absent from the config is a `DIFF`.
        #[arg(long)]
        installed: bool,
        /// Look for the install in the policy's logs from this block on: the
        /// block of the transaction that installed the permission, or an
        /// earlier one. For an RPC that does not serve the chain's earlier
        /// state, which is where the install's block is found without this.
        #[arg(long, requires = "installed")]
        from_block: Option<u64>,
    },
    /// Put the mandate on chain beside what the agent did under it since its
    /// last install (read-only): each allow entry, token, payee and venue
    /// marked used, with how often and when last, or UNUSED; the most a
    /// token moved in one operation and in one window, against its cap and
    /// budget. An entry nobody uses is still readable by anyone probing the
    /// agent: `--out` writes the config without what was unused, to install
    /// in place with `permission rotate --old-id <the same id>`.
    Review {
        #[command(flatten)]
        agent: AgentArgs,
        /// Look for the install in the policy's logs from this block on, as
        /// `permission show --installed --from-block` does.
        #[arg(long)]
        from_block: Option<u64>,
        /// Write the config without the unused entries, payees, venues and
        /// tokens to this new file (never over one). Caps, budgets and the
        /// window are kept; the config must be the mandate on chain.
        #[arg(long)]
        out: Option<PathBuf>,
        /// With `--out`: close a token's open payee list (`"anyone"`, or no
        /// `payees`) to the addresses it went to, or to `"none"` where it went
        /// to nobody. A config with an open list is installed and rotated to
        /// no more (#514), so a proposal from one needs this.
        #[arg(long, requires = "out")]
        close_payees: bool,
    },
    /// Read the mandate of any account's permission from the chain, with no
    /// config and no key (read-only): the permission's last install, every
    /// entry of it read back from the chain, and each module by address and
    /// code hash, held to this build's deployments for the chain. For someone
    /// on the other side of an agent, who has the account's address and
    /// nothing else, or the agent's id in an ERC-8004 identity registry
    /// (`--agent-id`). Exits with 2 where something is not established (code
    /// this build does not record, an entry the chain does not confirm, a
    /// venue's terms, which are on chain as a hash); 1 is an error, the chain
    /// not read among them.
    Read {
        /// The account whose permission is read.
        #[arg(long, required_unless_present = "agent_id", requires = "permission")]
        account: Option<Address>,
        /// The 4-byte hex permission id.
        #[arg(long, required_unless_present = "agent_id", requires = "account")]
        permission: Option<String>,
        /// In place of the two: the id of an agent in an ERC-8004 identity
        /// registry. The registry's wallet for the agent is the account,
        /// and the agent's registration file names the permission. The file
        /// is taken only where it names that wallet on this chain.
        #[arg(long, conflicts_with_all = ["account", "permission"])]
        agent_id: Option<u64>,
        /// The identity registry (default: the one this build knows on the
        /// chain).
        // a requirement of an argument that conflicts with one present is waived, so the conflict is said here too
        #[arg(long, requires = "agent_id", conflicts_with_all = ["account", "permission"])]
        registry: Option<Address>,
        /// The agent's registration file, fetched by the caller, where the
        /// agent's URI does not carry it: this command fetches nothing.
        #[arg(long, requires = "agent_id", conflicts_with_all = ["account", "permission"])]
        registration: Option<PathBuf>,
        /// The chain's RPC. Without it, `BASE_SEPOLIA_RPC_URL` or `RPC_URL`
        /// of the environment or of `--env-file`: a URL that carries a key
        /// is better kept there than on a command line.
        #[arg(long)]
        rpc: Option<String>,
        /// Optional .env with BASE_SEPOLIA_RPC_URL or RPC_URL, and
        /// RPC_TIMEOUT_SECS.
        #[arg(long)]
        env_file: Option<PathBuf>,
        /// Look for the install in the policy's logs from this block on, as
        /// `permission show --installed --from-block` does: for an RPC that
        /// does not serve the chain's earlier state.
        #[arg(long)]
        from_block: Option<u64>,
        /// Print JSON in place of the text: the mandate under `policy` in the
        /// form of a config's `policy`, the modules with their code hashes,
        /// and `notEstablished`.
        #[arg(long)]
        json: bool,
    },
    /// How much of each budget the current window has used (read-only): the
    /// native budget and each token's, with the share spent. For a script
    /// that tells the owner before a budget runs out. Where an operation of
    /// the window cannot be read, a token's count is written `up to`: the
    /// policy's own count, never less than what the window spent.
    Spent {
        #[command(flatten)]
        agent: AgentArgs,
        /// Exit with 2 when a budget's share spent is at or over this
        /// percentage (1 to 100); an error is 1 either way.
        #[arg(long, value_parser = clap::value_parser!(u8).range(1..=100))]
        alert_at: Option<u8>,
    },
    /// Install the permission the config describes alongside the existing
    /// ones — e.g. one window of a schedule (`policy.validAfter` …
    /// `validUntil`). Root operation signed by the owner key.
    Add {
        #[command(flatten)]
        agent: AgentArgs,
        /// Let the paymaster pay the gas.
        #[arg(long)]
        sponsored: bool,
        /// Print the batch calldata instead of sending it.
        #[arg(long)]
        dry_run: bool,
    },
    /// Set the allowance of each venue in the config back to one budget of
    /// the token it sells, and of each paymaster that bills a token to one
    /// budget of it. Root operation signed by the owner key. A venue or a
    /// paymaster takes tokens through this allowance, not through the
    /// mandate, so it is never more than one budget; the owner renews it
    /// when it is used up. A sponsor's is set to zero.
    Allowance {
        #[command(flatten)]
        agent: AgentArgs,
        /// Let the paymaster pay the gas.
        #[arg(long)]
        sponsored: bool,
    },
    /// Name the guardian of a permission's mandate, or remove it with
    /// `--guardian none` (root operation signed by the owner key). The
    /// guardian may pause a shape judge or a venue of that mandate and lift
    /// the pause; it cannot widen the mandate (#251). `permission rotate
    /// --guardian <address>` carries it over to the new permission (#838);
    /// `permission add` starts with none.
    Guardian {
        #[command(flatten)]
        agent: AgentArgs,
        /// 4-byte hex permission id; the config's when left out.
        #[arg(long)]
        id: Option<String>,
        /// The guardian's address, or `none`.
        #[arg(long)]
        guardian: String,
        /// Let the paymaster pay the gas.
        #[arg(long)]
        sponsored: bool,
    },
    /// Pause one module of a permission's mandate, a shape judge or a venue
    /// decoder, or lift the pause with `--lift` (root operation signed by the
    /// owner key). While paused the policy refuses its calls and the rest of
    /// the mandate runs. The guardian sends the same call from its own
    /// address (`docs/AGENT_CONFIG.md`).
    Pause {
        #[command(flatten)]
        agent: AgentArgs,
        /// 4-byte hex permission id; the config's when left out.
        #[arg(long)]
        id: Option<String>,
        /// The shape judge or venue decoder.
        #[arg(long)]
        module: Address,
        /// Lift the pause instead.
        #[arg(long)]
        lift: bool,
        /// Let the paymaster pay the gas.
        #[arg(long)]
        sponsored: bool,
    },
    /// Replace permission `old_id` with the one the config describes — new
    /// agent key and/or mandate — in one root operation. Pin `account` in
    /// the config first. The old permission's guardian and its pauses go on
    /// with the new one in the same operation (#251), as `--guardian` and
    /// `--paused` name them: both are asked for at every rotation (#838).
    Rotate {
        #[command(flatten)]
        agent: AgentArgs,
        /// The permission to replace. The config's own id replaces it in
        /// place: a new agent key, or a new second key in the hybrid
        /// experiment, under the same id, its spent amounts carried.
        #[arg(long)]
        old_id: String,
        /// The config the old permission was installed from, when this one
        /// no longer holds its venue's terms: the allowances the new
        /// mandate does not take over are taken back in the same operation.
        #[arg(long)]
        old_config: Option<PathBuf>,
        /// Start the new permission's budgets and totals from zero. By
        /// default it starts from what the old one spent (#287): a rotation
        /// does not refill a budget within its period, and one whose old
        /// permission cannot be read for what it spent is refused, since
        /// this is the only word for a start from zero (#837). It is the
        /// way off a policy from before #287. Under another period only the
        /// totals are carried (#487).
        #[arg(long)]
        no_carry: bool,
        /// The old permission's guardian, kept for the new one: its address,
        /// or `none` to rotate without one. The owner's word, not the
        /// node's (#838): the rotation is refused where the node shows
        /// another guardian than the address given, and without this option
        /// it is refused with what the node shows. A policy that carries the
        /// guardian itself (#846) reads it from the old permission's own
        /// record: `none` then unsets the one the node shows, and one the
        /// node does not show goes on.
        #[arg(long, value_name = "ADDRESS|none")]
        guardian: Option<String>,
        /// The modules of the new mandate (its shape judge, its venues'
        /// decoders) whose pause under the old permission is kept: their
        /// addresses separated by commas, or `none`. The node must show
        /// exactly those paused, else the rotation is refused with both: a
        /// rotation neither drops a pause nor adds one (#838). To rotate
        /// without a pause, lift it first (`permission pause --lift`). A
        /// policy that carries the pauses itself (#846) reads them from the
        /// old permission's own record, each with who set it; on an earlier
        /// one a pause carried over becomes the owner's.
        #[arg(long, value_name = "MODULE[,MODULE]|none")]
        paused: Option<String>,
        /// Add one payee to a token's payee list (#514): the config with the
        /// token's list and this address is rotated to, and written over the
        /// config once the rotation is included (not with `--dry-run`). The
        /// owner's step for an x402 seller the agent may not pay yet, which
        /// `x402 fetch`, `x402 quote` and `pay_x402` name. Refused for a
        /// token the mandate does not limit and for one paid to nobody
        /// (`"none"`). Given several times, all are added in the one
        /// rotation (#668).
        #[arg(long, num_args = 2, value_names = ["TOKEN", "ADDRESS"])]
        add_payee: Vec<Address>,
        /// Add the payees of a file in the one rotation (#668): a JSON list
        /// of `{"token": "0x…", "payee": "0x…", "name": "…"}`. A name is
        /// the file's word: it is printed beside the address and checked
        /// against nothing. Each entry is refused as `--add-payee` refuses
        /// one, and a token and address named twice is refused.
        #[arg(long, value_name = "FILE")]
        add_payees: Option<PathBuf>,
        /// Look for the old permission's install in the policy's logs from
        /// this block on, as `permission show --installed --from-block`
        /// does: the venues and the paymasters whose allowances are taken
        /// back are read from it.
        #[arg(long)]
        from_block: Option<u64>,
        /// Go on where the transaction that installed the old permission
        /// cannot be read. Its venues and its paymasters are listed there
        /// and nowhere else on chain, so without this the rotation is
        /// refused. With it the allowances to the venues and the paymasters
        /// that this config, `--old-config` and the deployments file name
        /// are taken back, and one to any other is left standing. Its
        /// earlier name, `--leave-paymaster-allowances`, is still taken.
        #[arg(long, alias = "leave-paymaster-allowances")]
        leave_unread_allowances: bool,
        /// Let the paymaster pay the gas.
        #[arg(long)]
        sponsored: bool,
        /// Print the batch calldata instead of sending it.
        #[arg(long)]
        dry_run: bool,
    },
}

#[derive(Subcommand)]
enum PaymasterCmd {
    /// Top up the paymaster's EntryPoint deposit from the gas wallet.
    Deposit {
        #[command(flatten)]
        agent: AgentArgs,
        #[arg(long)]
        wei: String,
    },
    /// List this account for sponsorship (owner only); --revoke delists it.
    Sponsor {
        #[command(flatten)]
        agent: AgentArgs,
        /// Gas budget for this account, in wei (charged per operation at its
        /// maximum cost, no refunds).
        #[arg(long, default_value = "0")]
        budget: u128,
        /// The most one operation may cost, in wei.
        #[arg(long, default_value = "0")]
        max_per_op: u128,
        /// Delist the account (budget 0).
        #[arg(long)]
        revoke: bool,
    },
    /// Stake the paymaster in the EntryPoint (owner only) — public bundlers
    /// require it before relaying sponsored operations.
    Stake {
        #[command(flatten)]
        agent: AgentArgs,
        #[arg(long)]
        wei: String,
        /// Seconds before a later unstake can be withdrawn.
        #[arg(long, default_value_t = 86_400)]
        unstake_delay_sec: u32,
    },
}

/// Which secure element a `key` command addresses: a TPM persistent handle
/// or a Secure Enclave key label — exactly one.
#[derive(Args)]
struct KeyRef {
    /// TPM 2.0: persistent handle (hex), e.g. 0x81010010.
    #[arg(long, value_parser = parse_hex_u32, conflicts_with = "enclave")]
    handle: Option<u32>,
    /// Apple Secure Enclave (macOS): key label.
    #[arg(long)]
    enclave: Option<String>,
    /// Windows TPM through CNG: key name.
    #[arg(long, conflicts_with_all = ["handle", "enclave"])]
    cng: Option<String>,
    /// TROPIC01 USB DevKit: serial port (e.g. /dev/ttyACM0); pair with --slot.
    #[arg(long, conflicts_with_all = ["handle", "enclave", "cng"])]
    tropic01: Option<String>,
    /// TROPIC01: ECC key slot (0..31).
    #[arg(long, default_value_t = 0)]
    slot: u16,
    /// YubiKey 5 PIV: key slot (9a, 9c, 9d, 9e or 82..95); `--yubikey` alone
    /// means 9c. Keys are generated with ykman (docs/YUBIKEY.md).
    #[arg(long, conflicts_with_all = ["handle", "enclave", "cng", "tropic01"], num_args = 0..=1, default_missing_value = "9c")]
    yubikey: Option<String>,
    /// YubiKey: serial number, to pick one of several plugged in.
    #[arg(long, requires = "yubikey")]
    serial: Option<u32>,
    /// Encrypted key file (owner / recovery keys only, e.g. on a USB drive):
    /// `create` asks for a passphrase and refuses to overwrite.
    #[arg(long, conflicts_with_all = ["handle", "enclave", "cng", "tropic01", "yubikey"])]
    keyfile: Option<PathBuf>,
    /// The owner's phone, by the label the key has in the config
    /// (docs/MOBILE_OWNER_DESIGN.md §2.1, §8.2): `create` enrolls a new key
    /// on the phone for the config's account, `show` prints the enrolled key.
    #[arg(long, conflicts_with_all = ["handle", "enclave", "cng", "tropic01", "yubikey", "keyfile"], requires = "agent")]
    phone: Option<String>,
    /// Phone: the agent config that names the account (`account` must be
    /// pinned) and, for `show`, the enrolled key.
    #[arg(long, requires = "phone")]
    agent: Option<PathBuf>,
}

#[derive(Subcommand)]
enum OwnerCmd {
    /// Root validator, and whether a recovery key is installed.
    Status {
        #[command(flatten)]
        agent: AgentArgs,
    },
    /// The hybrid experiment (docs/POST_QUANTUM.md): move the owner's and the
    /// recovery key to pairs, the config's `ownerSecondKey` and
    /// `recoverySecondKey`, in one owner operation. Then `permission rotate`
    /// with the agent's `secondKey` moves the agent. Only a build with
    /// `hybrid-experimental`.
    #[cfg(feature = "hybrid-experimental")]
    Hybrid {
        #[command(flatten)]
        agent: AgentArgs,
        /// After `owner recover` made the recovery pair root: hand the account
        /// to the config's owner key and owner second key (a new device's
        /// pair), signed by the recovery pair as root.
        #[arg(long)]
        as_recovery: bool,
        /// The way back: the owner's pair moves the owner's and the recovery
        /// key back to the P-256 validators.
        #[arg(long, conflicts_with = "as_recovery")]
        back: bool,
        #[arg(long)]
        sponsored: bool,
    },
    /// Install the config's `recovery` key, allowed only to take over root
    /// (owner operation, signed by the owner key).
    AddRecovery {
        #[command(flatten)]
        agent: AgentArgs,
        #[arg(long)]
        sponsored: bool,
    },
    /// Replace the installed recovery key with the config's `recovery` key
    /// (owner operation, signed by the owner key): for a recovery file that
    /// was stolen, lost, or changes hands. The old key can sign nothing
    /// afterwards.
    ReplaceRecovery {
        #[command(flatten)]
        agent: AgentArgs,
        /// Do not open the new recovery key. By default it is opened here
        /// and signs a fresh digest before anything is sent (a key file
        /// asks for its passphrase): a recovery key that cannot sign is
        /// otherwise found out when it is needed, with the owner key
        /// already gone. With this flag only its public half is read, as
        /// `add-recovery` does, and the key stays cold.
        #[arg(long)]
        skip_key_check: bool,
        #[arg(long)]
        sponsored: bool,
    },
    /// Remove the recovery key and install none (owner operation). After
    /// it, losing the owner key loses the account, and the key of the root
    /// validator cannot be replaced in place (`set-root --retire` of the
    /// same validator stands on the recovery validator meanwhile).
    RemoveRecovery {
        #[command(flatten)]
        agent: AgentArgs,
        /// Required: says that the account is to be left without a recovery key.
        #[arg(long)]
        leave_no_recovery: bool,
        /// Remove the key from this earlier recovery validator, one the
        /// deployments file keeps as `p256RecoveryValidatorV<n>` or
        /// `timelockedP256RecoveryValidatorV<n>` after a redeploy, instead of from the current one. After `owner
        /// add-recovery` has installed the key on the current validator, this
        /// leaves the account with that one and needs no --leave-no-recovery
        /// (docs/REDEPLOY.md).
        #[arg(long)]
        earlier: Option<Address>,
        #[arg(long)]
        sponsored: bool,
    },
    /// Install the validator that answers for the agent's vouchers on x402's
    /// payment channels (owner operation, once an account; docs/X402_CHANNELS.md).
    /// It holds no key and lets no operation through.
    AddVouchers {
        #[command(flatten)]
        agent: AgentArgs,
        #[arg(long)]
        sponsored: bool,
    },
    /// Take that validator off again (owner operation): no voucher given
    /// before is good until it is back (`add-vouchers`).
    RemoveVouchers {
        #[command(flatten)]
        agent: AgentArgs,
        #[arg(long)]
        sponsored: bool,
    },
    /// The owner key is lost: the recovery key makes itself root. A key with
    /// a delay (the config's `recoveryDelay`) does it in two steps: `--start`,
    /// and this command again once the delay is over.
    Recover {
        #[command(flatten)]
        agent: AgentArgs,
        /// Put the recovery on record, signed by the recovery key: from then
        /// on everybody can see it, and the delay runs. The gas wallet sends
        /// it; without one, the call is printed for any wallet to send.
        #[arg(long, conflicts_with = "sponsored")]
        start: bool,
        /// The recovery validator to run from: one the deployments file
        /// names, current or earlier, that holds a key of the account. Asked
        /// for where more than one earlier validator holds one.
        #[arg(long)]
        validator: Option<Address>,
        #[arg(long)]
        sponsored: bool,
    },
    /// Hand root to a new owner key on a validator the account has not used
    /// (signed by the current root: the owner key, or `--as-recovery`).
    SetRoot {
        #[command(flatten)]
        agent: AgentArgs,
        /// P256Validator instance not installed on this account yet.
        #[arg(long)]
        validator: Address,
        /// The new owner public key: `x,y` (hex), as `key show` prints it.
        /// Not needed with `--new-key`, which reads it from the key.
        #[arg(long, required_unless_present = "new_key")]
        public_key: Option<String>,
        /// The validator of the lost or replaced owner key: uninstalled in the
        /// same operation, so its key signs nothing any more (required after
        /// `recover`). May equal `--validator` to reuse that contract.
        #[arg(long)]
        retire: Option<Address>,
        /// The recovery key is root now (after `owner recover`).
        #[arg(long)]
        as_recovery: bool,
        /// Refuse unless `--public-key` has this fingerprint (`ABCDE-FGHIJ-KLMNO-PQRST`,
        /// as `key create --phone` prints it and the phone shows it): the
        /// handover goes to the key the owner saw, not to a pasted one.
        #[arg(long)]
        expect_fingerprint: Option<String>,
        /// The new key is the phone key with this label (`key create --phone`).
        /// Before anything is sent, the phone must show that it holds the
        /// key, by signing a fresh digest in a session of its own (the
        /// health check, `key check --phone`). An enrollment the phone did
        /// not keep stops here, not after root has gone to a key nobody
        /// holds. One of this and `--not-a-phone` is required.
        #[arg(long, requires = "public_key")]
        to_phone: Option<String>,
        /// The new key is not a phone's key, so no phone is asked to show
        /// it. One of this and `--to-phone` is required: the command cannot
        /// tell a phone's key from any other pasted `--public-key`, and
        /// root handed to a key nobody holds takes the account with it.
        /// The key shows that it can sign before anything is sent (issue
        /// #51): with `--new-key` in this command, or else the command
        /// prints a challenge, `key prove` answers it on the machine that
        /// holds the key, and the proof is pasted back here.
        #[arg(long, conflicts_with = "to_phone")]
        not_a_phone: bool,
        /// The new key is on this machine: the key as a config names it and
        /// `key create` prints it, e.g. '{"yubikey": {"slot": "9c"}}' or
        /// '{"tpm": "0x81010010"}'. It signs the proof of possession here,
        /// so one command does both, and `--public-key` is read from it.
        #[arg(long, requires = "not_a_phone", conflicts_with = "no_proof_of_possession")]
        new_key: Option<String>,
        /// Seconds the new key has to answer the challenge.
        #[arg(long, default_value_t = 900)]
        proof_timeout: u64,
        /// Hand the root over although the new key has not shown that it
        /// can sign. A fingerprint only tells which public key was pasted.
        /// If nobody can sign with the key — the private key is lost, was
        /// never made, or is on a device that no longer works — the
        /// account goes with it, unless a recovery key is installed and
        /// under control. Without this flag such a handover is refused.
        #[arg(long, requires = "not_a_phone")]
        no_proof_of_possession: bool,
        #[arg(long)]
        sponsored: bool,
    },
}

#[derive(Subcommand)]
enum KeyCmd {
    /// Generate a P-256 key inside the secure element.
    Create {
        #[command(flatten)]
        key: KeyRef,
        /// TPM storage parent for the new key.
        #[arg(long, default_value = "0x81000001", value_parser = parse_hex_u32)]
        parent: u32,
        /// TPM: seal the key to these PCRs (e.g. 0,2,4,7); it then signs only
        /// while the measured boot state matches today's.
        #[arg(long, value_delimiter = ',')]
        pcrs: Vec<u8>,
        /// TPM: protect the key with an authValue derived from this file's
        /// contents — for an owner key sharing the chip with the agent, a
        /// file only root can read (docs/KEY_POLICY.md, rule 3); refused
        /// unless group and others have no access to it (mode 0600).
        #[arg(long)]
        auth_file: Option<PathBuf>,
        /// Phone: accept an enrollment without attestation evidence (a
        /// simulator, or a platform without it). The laptop then cannot
        /// place the key in hardware; the config snippet says so.
        #[arg(long, requires = "phone", conflicts_with = "require_strongbox")]
        allow_no_attestation: bool,
        /// Phone: refuse a key that the attestation places in the
        /// processor's trusted mode (TEE) instead of a StrongBox
        /// (docs/MOBILE_OWNER_DESIGN.md §5.6). Decided on the attestation,
        /// never on the phone's own word.
        #[arg(long, requires = "phone")]
        require_strongbox: bool,
        /// Phone: refuse the enrollment when Google's list of revoked
        /// attestation certificates cannot be fetched. Without this the
        /// result and the config say "not checked".
        #[arg(long, requires = "phone", conflicts_with = "allow_no_attestation")]
        require_revocation_check: bool,
        /// Phone: accept a key from a phone whose verified boot state is
        /// Unverified. The integrity of its operating system is then not
        /// guaranteed, so this gives up the app's identity and the trust in
        /// the screen the fingerprint was read from; the hardware facts of
        /// the attestation still hold. A custom system on a locked
        /// bootloader (SelfSigned) needs no flag; a failed boot or an
        /// unlocked bootloader is refused with or without it.
        #[arg(long, requires = "phone", conflicts_with = "allow_no_attestation")]
        allow_unverified_boot: bool,
        /// Phone: also accept the app when its signing certificate has this
        /// SHA-256 digest (hex, colons allowed) — your own build of the
        /// app. The attestation names the certificate; a digest that is
        /// neither pinned in this CLI nor given here is refused, with the
        /// digest printed. May be repeated. Not in a `distribution` build,
        /// which accepts the pinned certificates alone.
        #[cfg(not(feature = "distribution"))]
        #[arg(long, requires = "phone")]
        android_app_digest: Vec<String>,
        /// Phone: write the enrollment — the request, the phone's answer and
        /// the attestation certificates (DER) — into this directory, for the
        /// off-device check (docs/MOBILE_OWNER_DESIGN.md §5.2) and for scripts.
        /// Each file is written with mode 0600.
        #[arg(long, requires = "phone")]
        out: Option<PathBuf>,
        /// Phone: the fingerprint the phone will show (`ABCDE-FGHIJ-…`, at
        /// least two groups), given up front instead of typed when the
        /// answer arrives: an answer with another key is refused. For
        /// scripts that know the key they expect.
        #[arg(long, requires = "phone", conflicts_with = "phone_skip_fingerprint")]
        phone_fingerprint: Option<String>,
        /// Phone: do not ask for the fingerprint the phone shows. The answer
        /// is still authenticated by the secret in the QR, which a host on
        /// the network does not have; what is skipped is the check against
        /// someone who could also read the QR. By default the CLI asks,
        /// because an enrollment is followed by a root handover.
        #[arg(long, requires = "phone")]
        phone_skip_fingerprint: bool,
        #[command(flatten)]
        session: PhoneSessionArgs,
    },
    /// The hybrid experiment (docs/POST_QUANTUM.md): make a second key for an
    /// agent, of a post-quantum scheme, and seal it to this machine's chip.
    /// Only a build with `hybrid-experimental` does; no regular build has it.
    #[cfg(feature = "hybrid-experimental")]
    Second {
        /// The second scheme: `mldsa65` (a key the Secure Enclave holds; the
        /// default since 2026-12-12, so that the agent's second key is in the
        /// chip as its first is), `leansphincs` (a seed sealed into a file:
        /// cheaper to check on chain, a key in a file on the day P-256 falls)
        /// or `slhdsa` (SLH-DSA, a seed sealed into a file, for Arc only:
        /// checked by Arc's own precompile, the cheapest there).
        #[arg(long, default_value = "mldsa65")]
        scheme: String,
        /// `leansphincs` and `slhdsa`: the file to write the sealed key to; a file that exists is not written over.
        #[arg(long)]
        out: Option<PathBuf>,
        /// `mldsa65`: the label the Secure Enclave keeps the key under.
        #[arg(long)]
        label: Option<String>,
    },
    /// Print the public key.
    Show {
        #[command(flatten)]
        key: KeyRef,
    },
    /// Remove the key from the secure element. It cannot be undone, so the
    /// key at the place named is shown first and removed only with `--yes`.
    Evict {
        #[command(flatten)]
        key: KeyRef,
        /// Remove the key shown. Without it the command shows the key and
        /// removes nothing.
        #[arg(long)]
        yes: bool,
    },
    /// Health check: open the key, sign a random digest and verify it — no
    /// transaction. For a key file this proves the passphrase still opens it.
    /// For a phone it is a session: the phone signs a digest it
    /// co-randomizes, which shows that it still holds the key.
    Check {
        #[command(flatten)]
        key: KeyRef,
        /// TPM: the key's auth file, for a key created with --auth-file.
        #[arg(long)]
        auth_file: Option<PathBuf>,
        /// TPM: the PCRs the key is sealed to, for a key created with --pcrs.
        /// The check then also shows that the measured boot state is still
        /// the one the key was created under.
        #[arg(long, value_delimiter = ',')]
        pcrs: Vec<u8>,
        #[command(flatten)]
        session: PhoneSessionArgs,
    },
    /// Show that this machine holds a key, for a root handover made on
    /// another machine (`owner set-root --not-a-phone`, which prints the
    /// challenge): the key signs the challenge, and the proof printed here
    /// is pasted there. Nothing is sent anywhere.
    Prove {
        /// The key, as a config names it and `key create` prints it, e.g.
        /// '{"yubikey": {"slot": "9c"}}' or '{"tpm": "0x81010010"}'.
        #[arg(long)]
        key: String,
        /// The challenge line `owner set-root` printed.
        #[arg(long)]
        challenge: String,
    },
    /// YubiKey: write the slot's attestation certificate (DER) — proof that
    /// the key was generated on this device, with its PIN and touch policies.
    /// Verify it off-device against Yubico's roots (docs/YUBIKEY.md).
    Attest {
        #[command(flatten)]
        key: KeyRef,
        /// Where to write the DER certificate (it names the device's serial
        /// number: keep it out of the repository).
        #[arg(long)]
        out: PathBuf,
    },
}

#[derive(Subcommand)]
enum AccountCmd {
    /// Counterfactual address, deployment state and balances.
    Status {
        #[command(flatten)]
        agent: AgentArgs,
    },
    /// Send ETH from the gas wallet to the account (it pays its own gas).
    Fund {
        #[command(flatten)]
        agent: AgentArgs,
        #[arg(long)]
        wei: String,
    },
    /// Print the exact `initialize` calldata and ERC-4337 initCode (debugging).
    InitData {
        #[command(flatten)]
        agent: AgentArgs,
    },
    /// Create the account with a plain call of the factory, from the gas
    /// wallet. For an account made from the owner's key alone (`ownerKeyOnly`):
    /// the owner then installs the first mandate (`permission add`).
    Create {
        #[command(flatten)]
        agent: AgentArgs,
    },
}

#[derive(Subcommand)]
enum OpCmd {
    /// Build a single call, sign it in hardware and submit via handleOps.
    Send {
        #[command(flatten)]
        agent: AgentArgs,
        #[arg(long)]
        target: Address,
        #[arg(long, default_value = "0")]
        wei: String,
        /// 0x-prefixed calldata (empty for a plain transfer)
        #[arg(long, default_value = "0x")]
        data: String,
        /// Sign with the owner key on the root path instead of the agent permission.
        #[arg(long)]
        root: bool,
        /// Let the paymaster pay instead of the account.
        #[arg(long)]
        sponsored: bool,
        /// Print the result as one JSON object on stdout (progress stays on
        /// stderr), for programs that drive the CLI.
        #[arg(long)]
        json: bool,
        /// Use this EntryPoint nonce (as printed in `nonce` of an earlier
        /// attempt) instead of the next free one: resending the same action
        /// can then never execute it twice.
        #[arg(long)]
        nonce: Option<String>,
        /// For `Safe.execTransaction` calldata: the Safe nonce this
        /// transaction is meant for. The operation becomes a batch that first
        /// asserts it on-chain, so a replay reverts instead of executing again
        /// (AgentPolicy admits Safe transactions only this way).
        #[arg(long)]
        safe_nonce: Option<String>,
    },
    /// Several calls as one operation: the mandate judges every one of
    /// them, and they execute together or not at all. This is how the agent
    /// uses a protocol that pulls tokens: the allowance, the call, and the
    /// allowance taken back, in one operation (`--allow`), since the mandate
    /// accepts an approval only with its withdrawal in the same operation.
    Batch {
        #[command(flatten)]
        agent: AgentArgs,
        /// One call, `<target>:<wei>:<0x calldata>`; repeat it for each call, in order.
        #[arg(long = "call")]
        calls: Vec<String>,
        /// An allowance for the length of the operation,
        /// `<token>:<spender>:<amount>` in the token's smallest units: the
        /// batch begins with `approve(spender, amount)` and ends with
        /// `approve(spender, 0)`. Repeatable.
        #[arg(long = "allow")]
        allowances: Vec<String>,
        /// Sign with the owner key on the root path instead of the agent permission.
        #[arg(long)]
        root: bool,
        /// Let the paymaster pay instead of the account.
        #[arg(long)]
        sponsored: bool,
        /// Print the result as one JSON object on stdout.
        #[arg(long)]
        json: bool,
        /// Use this EntryPoint nonce instead of the next free one (see `op send --nonce`).
        #[arg(long)]
        nonce: Option<String>,
    },
}

/// Wire format shared with `contracts/test`. Every field is 0x-prefixed hex so
/// Foundry's `vm.parseJsonBytes32` reads it directly.
#[derive(Serialize, Deserialize)]
struct Vector {
    backend: String,
    message: String,
    digest: String,
    r: String,
    s: String,
    x: String,
    y: String,
}

#[derive(Serialize)]
struct KeyInfo {
    key: String,
    x: String,
    y: String,
    fingerprint: String,
}

fn hex32(b: &[u8; 32]) -> String {
    format!("0x{}", hex::encode(b))
}

fn parse_permission_id(s: &str) -> Result<kernel::PermissionId> {
    let raw = hex::decode(s.trim_start_matches("0x")).context("permission id")?;
    let arr: [u8; 4] = raw.as_slice().try_into().map_err(|_| anyhow::anyhow!("permission id must be 4 bytes"))?;
    Ok(kernel::PermissionId::from(arr))
}

fn open_backend(backend: Backend, parent: u32, label: Option<String>, slot: u16) -> Result<Box<dyn HardwareSigner>> {
    match backend {
        Backend::Software => {
            #[cfg(feature = "insecure-software-keys")]
            {
                Ok(Box::new(SoftwareSigner::random()))
            }
            #[cfg(not(feature = "insecure-software-keys"))]
            {
                bail!("the software backend is not in this build (tests only: `--features insecure-software-keys`); name a hardware one with --backend")
            }
        }
        Backend::Tpm => {
            #[cfg(feature = "tpm")]
            {
                Ok(Box::new(hw_signer::tpm::TpmSigner::create_under(parent)?))
            }
            #[cfg(not(feature = "tpm"))]
            {
                let _ = parent;
                bail!("built without the `tpm` feature: cargo build --features tpm")
            }
        }
        Backend::Enclave => {
            let label = label.context("--backend enclave needs --label <key label>")?;
            #[cfg(all(feature = "secure-enclave", target_os = "macos"))]
            {
                Ok(Box::new(hw_signer::secure_enclave::SecureEnclaveSigner::open(&label)?))
            }
            #[cfg(not(all(feature = "secure-enclave", target_os = "macos")))]
            {
                bail!("Secure Enclave key {label}: needs macOS and `--features secure-enclave`")
            }
        }
        Backend::Cng => {
            let name = label.context("--backend cng needs --label <key name>")?;
            #[cfg(all(feature = "windows-tpm", target_os = "windows"))]
            {
                Ok(Box::new(hw_signer::windows_tpm::CngSigner::open(&name)?))
            }
            #[cfg(not(all(feature = "windows-tpm", target_os = "windows")))]
            {
                bail!("Windows TPM key {name}: needs Windows and `--features windows-tpm`")
            }
        }
        Backend::Yubikey => {
            let slot = label.unwrap_or_else(|| "9c".to_owned());
            #[cfg(feature = "yubikey")]
            {
                Ok(Box::new(agent::open_yubikey(None, &slot, agent::Role::Owner, true)?))
            }
            #[cfg(not(feature = "yubikey"))]
            {
                bail!("YubiKey PIV slot {slot}: needs `--features yubikey`")
            }
        }
        Backend::Tropic01 => {
            let port = label.context("--backend tropic01 needs --label <serial port> (and --slot)")?;
            #[cfg(feature = "tropic01")]
            {
                Ok(Box::new(hw_signer::tropic01::Tropic01Signer::open(&port, slot)?))
            }
            #[cfg(not(feature = "tropic01"))]
            {
                bail!("TROPIC01 key in slot {slot} on {port}: needs `--features tropic01`")
            }
        }
    }
}

fn print_key(key: String, pk: &PublicKey) -> Result<()> {
    let fingerprint = owner_core::fingerprint::fingerprint(pk);
    println!("{}", serde_json::to_string_pretty(&KeyInfo { key, x: hex32(&pk.x), y: hex32(&pk.y), fingerprint })?);
    Ok(())
}

enum KeyOp {
    Create { parent: u32, pcrs: Vec<u8>, auth_file: Option<PathBuf> },
    Show,
    Evict { yes: bool },
    Check { auth_file: Option<PathBuf>, pcrs: Vec<u8> },
}

/// Whether `key evict` goes on. Removing a key from a device cannot be
/// undone, and a mistyped handle or label names another key: the key at
/// `name` is shown, and it is removed only when the command carries `--yes`.
/// A place whose key cannot be read is not evicted at all, `--yes` or not:
/// what is there was not shown, so nothing was agreed to.
#[cfg_attr(not(any(feature = "tpm", feature = "tropic01", feature = "windows-tpm")), allow(dead_code))]
fn may_evict(name: &str, key: Result<PublicKey>, yes: bool) -> Result<bool> {
    match key {
        Ok(pk) => eprintln!("the key at {name}:\n  {}", chain::key_text(&pk, "  ")),
        Err(e) if yes => bail!("the key at {name} could not be read ({e:#}): nothing was removed, since --yes agrees to a key that was shown"),
        Err(e) => eprintln!("the key at {name} could not be read ({e:#})"),
    }
    if !yes {
        eprintln!("nothing was removed. Removing a key cannot be undone: if this is the key you mean, run the command again with --yes");
    }
    Ok(yes)
}

/// Sign a random digest with `signer` and verify it against its public key.
fn check_signer(name: String, signer: &dyn HardwareSigner) -> Result<()> {
    use rand_core::RngCore;
    let mut digest = [0u8; 32];
    rand_core::OsRng.fill_bytes(&mut digest);
    let pk = signer.public_key()?;
    let sig = signer.sign_digest(&digest)?;
    if !verify_p256(&digest, &sig, &pk) {
        bail!("{name}: the signature does not verify against the key's public half");
    }
    println!("OK: {name} signs\n  {}", chain::key_text(&pk, "  "));
    Ok(())
}

/// A key named as a config names it (what `key create` prints), opened as an
/// owner key is: the key a root handover goes to (issue #51).
fn open_key_spec(spec: &str) -> Result<Box<dyn HardwareSigner>> {
    const FORM: &str =
        "the key, as a config names it and `key create` prints it, e.g. '{\"yubikey\": {\"slot\": \"9c\"}}' or '{\"tpm\": \"0x81010010\"}'";
    // before the spec is read in full: a phone's spec needs fields this proof has no use for
    let named: serde_json::Value = serde_json::from_str(spec).context(FORM)?;
    if named.get("phone").is_some() {
        bail!("a phone shows that it holds its key in a session of its own: `owner set-root --to-phone <label>`");
    }
    let spec: agent::KeySpec = serde_json::from_value(named).context(FORM)?;
    agent::open_signer(&spec, agent::Role::Owner)
}

/// `key prove`: the key's half of the proof of possession (issue #51).
fn prove_key(spec: &str, challenge: &str) -> Result<()> {
    let challenge = possession::Challenge::parse(challenge)?;
    eprintln!(
        "asked to show that this machine holds the key {}\n  for account {} on chain {}\n  \
         this is the step before that account's root is handed to the key; nothing is sent from here",
        owner_core::fingerprint::fingerprint(&challenge.key),
        challenge.account,
        challenge.chain_id
    );
    let at = possession::now()?;
    if at > challenge.expires {
        eprintln!("  note: by this machine's clock the challenge expired {} s ago; the machine that asked decides", at.saturating_sub(challenge.expires));
    } else {
        eprintln!("  the challenge is good for another {} s", challenge.expires.saturating_sub(at));
    }
    let signer = open_key_spec(spec)?;
    println!("{}", challenge.prove(signer.as_ref())?);
    eprintln!("paste the line above where `owner set-root` is waiting");
    Ok(())
}

/// The new key is on another machine (issue #51): print the challenge, and
/// read the proof that `key prove` printed there. A line that is not the
/// proof (the wrong line, a paste cut short) is said to be so and the next
/// one is read, until one verifies or the challenge expires: a bad paste
/// does not cost a new challenge and a second trip to the other machine.
fn ask_for_proof(challenge: &possession::Challenge, seconds: u64) -> Result<()> {
    eprintln!(
        "\nBefore the root goes to this key, the key shows that it can sign. On the machine that holds it, run\n\n  \
         agent-signer key prove --key '<the key, as a config names it>' --challenge <the line below>\n\n\
         and paste the line that command prints here, within {seconds} s. For a key on this machine,\n\
         --new-key '<the key>' does both in one command.\n\nchallenge:"
    );
    println!("{}", challenge.line());
    let mut refused = false;
    loop {
        let mut line = String::new();
        if std::io::stdin().read_line(&mut line).context("reading the proof of possession")? == 0 {
            if refused {
                bail!("no proof was accepted; nothing sent");
            }
            bail!(
                "no proof of possession, and the root is not handed to a key that has not shown it can sign: a key nobody \
                 can sign with takes the account with it. Give the proof (`key prove` on the key's machine, or --new-key \
                 for a key on this one), or say --no-proof-of-possession. Nothing sent"
            );
        }
        // the clock first: once the challenge has expired, any line ends the wait, an empty one too
        let at = possession::now()?;
        if line.trim().is_empty() {
            if at > challenge.expires {
                bail!("the challenge expired {} s ago and no proof was accepted: run the command again. Nothing sent", at.saturating_sub(challenge.expires));
            }
            continue;
        }
        match challenge.verify(&line, at) {
            Ok(()) => return Ok(()),
            Err(e) if at > challenge.expires => return Err(e.context("nothing sent")),
            Err(e) => {
                refused = true;
                eprintln!("not accepted: {e:#}\npaste the proof again ({} s left), or end the command", challenge.expires.saturating_sub(at));
            }
        }
    }
}

fn run_key(cmd: KeyCmd) -> Result<()> {
    let (key, op) = match cmd {
        KeyCmd::Create {
            key,
            parent,
            pcrs,
            auth_file,
            allow_no_attestation,
            require_strongbox,
            require_revocation_check,
            allow_unverified_boot,
            #[cfg(not(feature = "distribution"))]
            android_app_digest,
            out,
            phone_fingerprint,
            phone_skip_fingerprint,
            session,
        } => {
            if let (Some(label), Some(cfg)) = (&key.phone, &key.agent) {
                session.configure();
                let confirm = match (phone_fingerprint, phone_skip_fingerprint) {
                    (Some(fp), _) => phone::FingerprintSource::Given(fp),
                    (None, true) => phone::FingerprintSource::Skipped,
                    (None, false) => phone::FingerprintSource::Prompt,
                };
                #[cfg(not(feature = "distribution"))]
                let signing_digests = android_app_digest
                    .iter()
                    .map(|d| attestation::parse_digest(d))
                    .collect::<Result<_, _>>()
                    .map_err(|e| anyhow::anyhow!("--android-app-digest: {e}"))?;
                #[cfg(feature = "distribution")]
                let signing_digests = Vec::new();
                let policy = phone::AttestationPolicy {
                    allow_none: allow_no_attestation,
                    signing_digests,
                    require_strongbox,
                    require_revocation_check,
                    allow_unverified_boot,
                };
                return phone_enroll(label, cfg, &policy, out.as_deref(), confirm);
            }
            (key, KeyOp::Create { parent, pcrs, auth_file })
        }
        #[cfg(feature = "hybrid-experimental")]
        KeyCmd::Second { scheme, out, label } => return hybrid::create_second(&scheme, out.as_deref(), label.as_deref()),
        KeyCmd::Show { key } => (key, KeyOp::Show),
        KeyCmd::Evict { key, yes } => (key, KeyOp::Evict { yes }),
        KeyCmd::Check { key, auth_file, pcrs, session } => {
            session.configure();
            (key, KeyOp::Check { auth_file, pcrs })
        }
        KeyCmd::Prove { key, challenge } => return prove_key(&key, &challenge),
        KeyCmd::Attest { key, out } => return yubikey_attest(key, &out),
    };
    if let (Some(label), Some(cfg)) = (&key.phone, &key.agent) {
        return phone_key(label, cfg, op);
    }
    if let Some(path) = key.keyfile {
        return keyfile_key(&path, op);
    }
    if let Some(slot) = key.yubikey {
        return yubikey_key(&slot, key.serial, op);
    }
    match (key.handle, key.enclave, key.cng, key.tropic01) {
        (Some(handle), None, None, None) => tpm_key(handle, op),
        (None, Some(label), None, None) => enclave_key(&label, op),
        (None, None, Some(name), None) => cng_key(&name, op),
        (None, None, None, Some(port)) => tropic01_key(&port, key.slot, op),
        _ => bail!(
            "give exactly one of --handle (TPM), --enclave <label> (Secure Enclave), --cng <name> (Windows TPM), --tropic01 <port> (TROPIC01), --yubikey [slot] (YubiKey PIV), --keyfile <path> or --phone <label> --agent <config>"
        ),
    }
}

/// `key create --phone <label> --agent <cfg>`: the enrollment session
/// (docs/MOBILE_OWNER_DESIGN.md §2.1). Prints the new key, its fingerprint
/// and the config snippet; nothing on-chain. The handover is the owner's
/// next step: `owner set-root … --expect-fingerprint <fp>`.
fn phone_enroll(
    label: &str,
    cfg_path: &Path,
    policy: &phone::AttestationPolicy,
    out: Option<&Path>,
    confirm: phone::FingerprintSource,
) -> Result<()> {
    if !owner_core::enroll::valid_key_label(label) {
        bail!("the phone key's label must be 1 to 64 characters of plain text (printable ASCII): the phone shows it");
    }
    let (cfg, base) = AgentConfig::load(cfg_path)?;
    let dep = cfg.load_deployments(&base)?;
    let account = cfg.account.context(
        "the enrollment names an existing account: pin `account` in the config first (`account status` prints it; \
         docs/MOBILE_OWNER_DESIGN.md §5.5)",
    )?;
    if matches!(confirm, phone::FingerprintSource::Prompt) && !std::io::IsTerminal::is_terminal(&std::io::stdin()) {
        bail!("the owner confirms the fingerprint the phone shows, and this is not a terminal to ask on: pass --phone-fingerprint <fp>, or --phone-skip-fingerprint to rely on the QR's secret alone");
    }
    let pins = phone::laptop_pins(&dep);
    if !pins.is_empty() {
        eprintln!("names sent to the phone for addresses its build does not know (it shows them as unverified):");
        for (address, name) in &pins {
            eprintln!("  {address}  {name}");
        }
    }
    let confirmed = !matches!(confirm, phone::FingerprintSource::Skipped);
    let phone::Enrolled { request, answer, enrollment: e, evidence } =
        phone::enroll(label, dep.chain_id, dep.entry_point, account, pins, policy, confirm)?;
    let fp = owner_core::fingerprint::fingerprint(&e.public_key);
    let (x, y) = (hex32(&e.public_key.x), hex32(&e.public_key.y));
    let app = e.app.as_ref().map(|a| format!("{} {} (core {})", a.platform, a.version, a.core)).unwrap_or_else(|| "unknown".into());
    let pin = if e.device_credential { ", device PIN also unlocks" } else { "" };
    println!("enrolled phone owner key {label:?} for account {account} (chain {})", dep.chain_id);
    println!("  public key     x = {x}\n                 y = {y}");
    println!("  fingerprint    {fp}   {}", if confirmed { "(confirmed against the phone's screen)" } else { "← not confirmed here (--phone-skip-fingerprint): the phone shows the same one" });
    // what the config records about the key's hardware: the attested tier, or that there is no
    // evidence; and whether the chain was checked against the revocation list at that time
    let revocation = match &evidence {
        Some(ev) if ev.revocation.is_ok() => "checked",
        _ => "not checked",
    };
    let boot_state = evidence.as_ref().map(|ev| ev.attested.boot_state.as_str()).unwrap_or("none");
    let attestation = match &evidence {
        Some(ev) => {
            let a = &ev.attested;
            let tier = match a.tier {
                attestation::Tier::StrongBox => "strongbox — a separate secure chip",
                attestation::Tier::Tee => "tee — the processor's trusted mode, not a separate secure chip",
            };
            println!("  security level {tier} (attested){pin}");
            println!(
                "  attestation    verified: {} certificates to {}; made for this request; the key is the one above; \
                 generated in the hardware, signs only after a biometric check",
                a.chain_len, a.root
            );
            println!(
                "  made by        {} version code {}, signing certificate {}{}",
                a.package,
                a.version_code,
                hex::encode(a.signing_digest),
                if attestation::PINNED_SIGNING_DIGESTS.contains(&a.signing_digest) { " (pinned)" } else { " (accepted by --android-app-digest)" }
            );
            println!("  boot state     {} (the phone's operating system, as its verified boot reports it)", a.boot_state.as_str());
            match &ev.revocation {
                Ok(entries) => println!("  revocation     none of the chain is on Google's list ({entries} entries, fetched now)"),
                Err(why) => println!("  revocation     NOT checked ({why}): the config will say so; --require-revocation-check refuses instead"),
            }
            for w in &a.warnings {
                println!("  warning        {w}");
            }
            println!("  note           attestation is evidence of where the key lives, not of whose phone it is; that is the QR's secret");
            a.tier.as_str()
        }
        None => {
            println!("  security level {} (the phone's own word){pin}", e.security_level);
            println!("  attestation    none — the laptop cannot place this key in hardware");
            "none"
        }
    };
    println!("  app            {app}");
    println!();
    println!("Nothing changed on-chain. Next, signed by the current owner key:");
    println!("  agent-signer owner set-root --agent {} --validator <P256Validator> --public-key {x},{y} --expect-fingerprint {fp} --to-phone {label} [--retire <validator>]", cfg_path.display());
    println!("--to-phone makes the handover wait for the phone: one more QR, on which the phone shows that it holds this key.");
    println!("Do not hand root to a phone key without it: if the phone did not keep the key, the account goes with it.");
    println!("then point the config's owner at the phone (ownerPublicKey stays the account's creation key):");
    println!(
        "{}",
        serde_json::to_string_pretty(&serde_json::json!({
            "owner": {"phone": {
                "label": label,
                "platform": e.app.as_ref().map(|a| a.platform.as_str()).unwrap_or("unknown"),
                "attestation": attestation,
                "revocation": revocation,
                "bootState": boot_state,
                "deviceCredential": e.device_credential,
                "publicKey": {"x": x, "y": y},
                "fingerprint": fp,
            }}
        }))?
    );
    if let Some(dir) = out {
        std::fs::create_dir_all(dir).with_context(|| format!("creating {}", dir.display()))?;
        // the records identify the phone: owner-only
        agent::write_private(&dir.join("enroll-request.json"), &request)?;
        agent::write_private(&dir.join("enroll-response.json"), &answer)?;
        for (i, der) in e.attestation.iter().enumerate() {
            agent::write_private(&dir.join(format!("attest-{i}.der")), der)?;
        }
        eprintln!("enrollment written to {} ({} attestation certificates)", dir.display(), e.attestation.len());
    }
    Ok(())
}

/// `key show / check / evict --phone`: the phone's key lives on the phone;
/// `show` reads the config, the rest is not a laptop operation.
fn phone_key(label: &str, cfg_path: &Path, op: KeyOp) -> Result<()> {
    use agent::KeySpec;
    let (cfg, base) = AgentConfig::load(cfg_path)?;
    let spec = [Some(&cfg.owner), cfg.recovery.as_ref(), Some(&cfg.agent)]
        .into_iter()
        .flatten()
        .find(|k| matches!(k, KeySpec::Phone { label: l, .. } if l == label))
        .with_context(|| format!("no phone key labelled {label:?} in {}", cfg_path.display()))?;
    let KeySpec::Phone { public_key, fingerprint, attestation, revocation, boot_state, .. } = spec else { unreachable!() };
    match op {
        KeyOp::Show => {
            let pk = public_key.parse(&format!("phone {label}: publicKey"))?;
            let actual = owner_core::fingerprint::fingerprint(&pk);
            print_key(format!("phone {label}"), &pk)?;
            if fingerprint.eq_ignore_ascii_case(&actual) {
                println!("fingerprint {actual}");
                println!("attestation {}", attestation.as_deref().unwrap_or("not recorded"));
                println!("revocation  {}", revocation.as_deref().unwrap_or("not recorded"));
                println!("boot state  {}", boot_state.as_deref().unwrap_or("not recorded"));
                Ok(())
            } else {
                bail!("the config's fingerprint {fingerprint} does not match the publicKey's ({actual})")
            }
        }
        KeyOp::Create { .. } => unreachable!("handled by phone_enroll"),
        KeyOp::Evict { .. } => bail!(
            "a phone key is deleted on the phone, after a `set-root` away from it: in the owner app, Delete on that enrollment \
             (it asks twice, then for the biometric check). Look at `owner status` first: a key that is still the root key \
             takes the account with it"
        ),
        KeyOp::Check { .. } => {
            let pk = public_key.parse(&format!("phone {label}: publicKey"))?;
            let account = cfg.account.context("the health check names the account the key is for: pin `account` in the config first")?;
            phone::prove_possession(label, cfg.load_deployments(&base)?.chain_id, account, &pk)?;
            println!("OK: phone {label} holds its key {} (signed a fresh digest)", owner_core::fingerprint::fingerprint(&pk));
            Ok(())
        }
    }
}

#[cfg(feature = "yubikey")]
fn yubikey_key(slot: &str, serial: Option<u32>, op: KeyOp) -> Result<()> {
    use agent::Role;
    match op {
        KeyOp::Create { .. } => bail!(
            "YubiKey keys are generated by ykman, which holds the management key and fixes the PIN and touch \
             policies for the life of the key:\n  ykman piv keys generate -a ECCP256 --pin-policy ALWAYS \
             --touch-policy ALWAYS {slot} <pubkey.pem>\n(docs/YUBIKEY.md)"
        ),
        KeyOp::Evict { .. } => bail!("a PIV slot cannot be emptied, only overwritten: generate a new key into it with ykman"),
        KeyOp::Show => {
            let s = agent::open_yubikey(serial, slot, Role::Owner, false)?;
            print_key(yubikey_name(&s), &s.public_key()?)
        }
        KeyOp::Check { .. } => {
            let s = agent::open_yubikey(serial, slot, Role::Owner, true)?;
            check_signer(yubikey_name(&s), &s)
        }
    }
}

#[cfg(feature = "yubikey")]
fn yubikey_name(s: &hw_signer::yubikey_piv::YubiKeyPivSigner) -> String {
    format!(
        "YubiKey {} slot {} (PIN {:?}, touch {:?})",
        s.serial(),
        hw_signer::yubikey_piv::slot_name(s.slot()),
        s.pin_policy(),
        s.touch_policy()
    )
}

#[cfg(feature = "yubikey")]
fn yubikey_attest(key: KeyRef, out: &std::path::Path) -> Result<()> {
    let slot = key.yubikey.context("`key attest` is for YubiKey keys: --yubikey [slot]")?;
    let s = agent::open_yubikey(key.serial, &slot, agent::Role::Owner, false)?;
    let der = s.attestation()?;
    agent::write_private(out, &der)?;
    println!("attestation certificate of slot {slot} ({} bytes DER) written to {}", der.len(), out.display());
    println!("it names the device's serial number: keep it out of the repository");
    println!(
        "verify: openssl x509 -inform DER -in {out} -out slot.pem && ykman piv certificates export f9 f9.pem && \
         openssl verify -CAfile yubico-ca-1.pem -untrusted yubico-intermediate.pem -untrusted f9.pem slot.pem  (docs/YUBIKEY.md)",
        out = out.display()
    );
    Ok(())
}

#[cfg(not(feature = "yubikey"))]
fn yubikey_key(slot: &str, _: Option<u32>, _: KeyOp) -> Result<()> {
    bail!("YubiKey PIV slot {slot}: needs `--features yubikey`")
}

#[cfg(not(feature = "yubikey"))]
fn yubikey_attest(_: KeyRef, _: &std::path::Path) -> Result<()> {
    bail!("`key attest` needs `--features yubikey`")
}

#[cfg(feature = "tropic01")]
fn tropic01_key(port: &str, slot: u16, op: KeyOp) -> Result<()> {
    use hw_signer::tropic01::Tropic01Signer;
    let name = format!("{port} slot {slot}");
    match op {
        KeyOp::Create { .. } => print_key(name, &Tropic01Signer::create(port, slot)?.public_key()?),
        KeyOp::Show => print_key(name, &Tropic01Signer::open(port, slot)?.public_key()?),
        KeyOp::Check { .. } => check_signer(name, &Tropic01Signer::open(port, slot)?),
        KeyOp::Evict { yes } => {
            let signer = Tropic01Signer::open(port, slot)?;
            if may_evict(&name, signer.public_key().map_err(Into::into), yes)? {
                signer.erase()?;
                println!("erased {name}");
            }
            Ok(())
        }
    }
}

#[cfg(not(feature = "tropic01"))]
fn tropic01_key(port: &str, slot: u16, _: KeyOp) -> Result<()> {
    bail!("TROPIC01 key in slot {slot} on {port}: needs `--features tropic01`")
}

#[cfg(all(feature = "windows-tpm", target_os = "windows"))]
fn cng_key(name: &str, op: KeyOp) -> Result<()> {
    use hw_signer::windows_tpm::CngSigner;
    match op {
        KeyOp::Create { .. } => print_key(name.into(), &CngSigner::create(name)?.public_key()?),
        KeyOp::Show => print_key(name.into(), &CngSigner::open(name)?.public_key()?),
        KeyOp::Check { .. } => check_signer(name.into(), &CngSigner::open(name)?),
        KeyOp::Evict { yes } => {
            let signer = CngSigner::open(name)?;
            if may_evict(name, signer.public_key().map_err(Into::into), yes)? {
                signer.delete()?;
                println!("deleted {name}");
            }
            Ok(())
        }
    }
}

#[cfg(not(all(feature = "windows-tpm", target_os = "windows")))]
fn cng_key(name: &str, _: KeyOp) -> Result<()> {
    bail!("Windows TPM key {name}: needs Windows and `--features windows-tpm`")
}

#[cfg(feature = "tpm")]
fn tpm_key(handle: u32, op: KeyOp) -> Result<()> {
    use hw_signer::tpm::TpmSigner;
    let name = format!("0x{handle:08x}");
    match op {
        KeyOp::Create { parent, pcrs, auth_file } => {
            let mut signer = match (&auth_file, pcrs.is_empty()) {
                (None, true) => TpmSigner::create_under(parent)?,
                (None, false) => TpmSigner::create_sealed_under(parent, &pcrs)?,
                (Some(file), true) => {
                    let secret = agent::read_auth_file(file)?;
                    TpmSigner::create_protected_under(parent, &secret)?
                }
                (Some(_), false) => bail!("--auth-file and --pcrs do not combine"),
            };
            signer.persist(handle)?;
            if !pcrs.is_empty() {
                eprintln!("sealed to PCRs {pcrs:?}: reference it as {{\"tpm\": {{\"handle\": \"{name}\", \"pcrs\": {pcrs:?}}}}}");
            }
            if let Some(file) = &auth_file {
                eprintln!(
                    "protected by the secret in {}: reference it as {{\"tpm\": {{\"handle\": \"{name}\", \"authFile\": \"{}\"}}}}; \
                     keep that file root-only (0600)",
                    file.display(),
                    file.display()
                );
            }
            print_key(name, &signer.public_key()?)
        }
        KeyOp::Show => print_key(name, &TpmSigner::open_persistent(handle)?.public_key()?),
        KeyOp::Check { auth_file, pcrs } => match (auth_file, pcrs.is_empty()) {
            (Some(file), true) => {
                let secret = agent::read_auth_file(&file)?;
                check_signer(name, &TpmSigner::open_persistent_protected(handle, &secret)?)
            }
            (None, false) => check_signer(name, &TpmSigner::open_persistent_sealed(handle, &pcrs)?),
            // a sealed key opened plainly is named by the backend (#49); every other
            // refusal keeps the TPM's words
            (None, true) => check_signer(name, &TpmSigner::open_persistent(handle)?),
            (Some(_), false) => bail!("--auth-file and --pcrs do not combine"),
        },
        KeyOp::Evict { yes } => {
            // a handle is typed by hand: show which key is there before it is gone for good (#178)
            let key = TpmSigner::open_persistent(handle).and_then(|s| s.public_key()).map_err(Into::into);
            if may_evict(&name, key, yes)? {
                TpmSigner::evict(handle)?;
                println!("evicted {name}");
            }
            Ok(())
        }
    }
}

#[cfg(not(feature = "tpm"))]
fn tpm_key(_: u32, _: KeyOp) -> Result<()> {
    bail!("TPM keys need the `tpm` feature: cargo build --features tpm")
}

/// An encrypted key file: created with a passphrase typed twice; its public
/// key is readable without one. There is nothing to evict: delete the file.
fn keyfile_key(path: &std::path::Path, op: KeyOp) -> Result<()> {
    let name = path.display().to_string();
    match op {
        KeyOp::Create { .. } => {
            eprintln!("creating {name}: choose a passphrase; it is never stored and cannot be recovered");
            let passphrase = keyfile::prompt(true)?;
            let pk = keyfile::create(path, passphrase.as_bytes())?;
            eprintln!("reference it as {{\"keyfile\": \"{name}\"}}; keep a second copy on another medium");
            print_key(name, &pk)
        }
        KeyOp::Show => print_key(name, &keyfile::public_key(path)?),
        KeyOp::Check { .. } => {
            let passphrase = keyfile::prompt(false)?;
            check_signer(name, &keyfile::open(path, passphrase.as_bytes())?)
        }
        KeyOp::Evict { .. } => bail!("a key file is not stored in a device: delete {name} yourself if you mean to"),
    }
}

#[cfg(all(feature = "secure-enclave", target_os = "macos"))]
fn enclave_key(label: &str, op: KeyOp) -> Result<()> {
    use hw_signer::secure_enclave::SecureEnclaveSigner;
    match op {
        KeyOp::Create { .. } => print_key(label.into(), &SecureEnclaveSigner::create(label)?.public_key()?),
        KeyOp::Show => print_key(label.into(), &SecureEnclaveSigner::open(label)?.public_key()?),
        KeyOp::Check { .. } => check_signer(label.into(), &SecureEnclaveSigner::open(label)?),
        KeyOp::Evict { yes } => {
            // The target is the file, also one that no longer opens (#389): altered, copied
            // from another Mac, left by a reset, or damaged. No key is opened and the enclave
            // is not asked: what is shown is what the file holds.
            let path = SecureEnclaveSigner::key_file(label)?;
            if !path.exists() {
                bail!("no Secure Enclave key labelled {label} ({})", path.display());
            }
            eprintln!("the key file of {label}: {}", path.display());
            match SecureEnclaveSigner::stored_public_key(label) {
                Ok(pk) => eprintln!("the public key it holds, as read from the file and not verified:\n  {}", chain::key_text(&pk, "  ")),
                Err(why) => eprintln!("it gives no public key: {why}"),
            }
            if !yes {
                eprintln!("nothing was removed. Removing a key cannot be undone: if this is the file you mean, run the command again with --yes");
                return Ok(());
            }
            SecureEnclaveSigner::remove(label)?;
            println!("deleted {label}");
            Ok(())
        }
    }
}

#[cfg(not(all(feature = "secure-enclave", target_os = "macos")))]
fn enclave_key(label: &str, _: KeyOp) -> Result<()> {
    bail!("Secure Enclave key {label}: needs macOS and `--features secure-enclave`")
}

async fn session(args: &AgentArgs) -> Result<Session> {
    session_with(args, AgentConfig::load(&args.agent)?.0).await
}

/// A session on `cfg` in place of the file's config, its paths read against
/// the file's folder.
async fn session_with(args: &AgentArgs, cfg: AgentConfig) -> Result<Session> {
    args.phone.configure();
    let env = Env::load(args.env_file.as_deref(), args.bundler.as_deref())?;
    Session::open(&env, cfg, &args.agent).await
}

/// `Safe.execTransaction(...)` selector.
const SAFE_EXEC_TRANSACTION: [u8; 4] = [0x6a, 0x76, 0x12, 0x02];

/// `op send` and the MCP server's `send_call`: one call (target, value,
/// calldata), a Safe transaction only with the nonce of the Safe it is meant for.
async fn op_send(
    s: &Session,
    (target, value, data): (Address, U256, Bytes),
    root: bool,
    sponsored: bool,
    nonce: Option<U256>,
    safe_nonce: Option<U256>,
) -> Result<chain::Included> {
    let is_safe_exec = data.len() >= 4 && data[..4] == SAFE_EXEC_TRANSACTION;
    match safe_nonce {
        Some(n) if is_safe_exec => s.send_safe_guarded(target, value, data, n, root, sponsored, nonce).await,
        Some(_) => bail!("--safe-nonce applies to Safe.execTransaction calldata only"),
        None if is_safe_exec && !root => bail!(
            "a Safe transaction needs --safe-nonce <n>, the Safe nonce it is meant for: \
             the agent's mandate admits it only paired with an on-chain nonce assertion"
        ),
        None => s.send_op(target, value, data, root, sponsored, nonce).await,
    }
}

/// An included operation as `op send --json` prints it.
fn included_json(s: &Session, inc: &chain::Included) -> serde_json::Value {
    serde_json::json!({
        "account": s.account.to_string(),
        "userOpHash": inc.user_op_hash.to_string(),
        "nonce": format!("{:#x}", inc.nonce),
        "tx": inc.tx.to_string(),
        "block": inc.block,
        "gasUsed": inc.gas_used,
    })
}

/// The stack the CLI runs on. An unoptimized build needs more than 1 MiB for
/// the command dispatch below, and 1 MiB is all a Windows process's main
/// thread has: there a debug build overflowed its stack on every command,
/// `key show` included. The work therefore runs on a thread whose stack is
/// stated here, the same on every platform.
const STACK_BYTES: usize = 16_777_216;

fn main() -> Result<()> {
    let work = std::thread::Builder::new().stack_size(STACK_BYTES).spawn(|| {
        tokio::runtime::Builder::new_multi_thread().enable_all().build().context("starting the runtime")?.block_on(decided())
    })?;
    match work.join() {
        // nothing was decided: a code of its own, so that a script takes it neither for a check
        // that passed nor for one that found something (#834)
        Ok(Err(e)) if decision::of(&e).is_some() => {
            eprintln!("Error: {}", decision::words(&e));
            std::process::exit(decision::EXIT)
        }
        Ok(result) => result,
        Err(panic) => std::panic::resume_unwind(panic),
    }
}

/// The command, held to one block a decision (#834). What it read is held
/// against the chain once more when it ends. A run that ends indeterminate
/// before anything was signed, sent or printed is made once more, from a
/// fresh block; a second one stands.
async fn decided() -> Result<()> {
    match decision::close(run().await, true).await {
        Err(e) if decision::runs_again(&e) => {
            decision::reset();
            decision::close(run().await, true).await
        }
        ended => ended,
    }
}

/// `--max-amount` of `x402 fetch` and of `x402 quote`: an option that asks
/// more is not paid, and is not quoted payable, with the same words.
fn within_max(max: Option<U256>) -> impl Fn(Address, U256) -> Result<()> {
    move |token, value| match max {
        Some(max) if value > max => bail!("the server asks {value} base units of {token}, more than --max-amount {max}"),
        _ => Ok(()),
    }
}

async fn run() -> Result<()> {
    // A command line the parser refuses is an error, 1. The parser's own code for it is 2, which
    // is what `health`, `permission read`, `permission show --check` and `permission spent
    // --alert-at` say when their check was made and found something (#698). Help and the
    // version are no error.
    let cli = Cli::try_parse().unwrap_or_else(|refused| {
        let _ = refused.print();
        std::process::exit(if refused.use_stderr() { 1 } else { 0 })
    });
    match cli.cmd {
        Cmd::Vector { message, backend, parent, label, slot } => {
            let signer = open_backend(backend, parent, label, slot)?;
            let digest: [u8; 32] = Sha256::digest(message.as_bytes()).into();
            let sig = signer.sign_digest(&digest)?;
            let pk = signer.public_key()?;
            if !verify_p256(&digest, &sig, &pk) {
                bail!("self-check failed: signature does not verify");
            }
            let v = Vector {
                backend: format!("{backend:?}").to_lowercase(),
                message,
                digest: hex32(&digest),
                r: hex32(&sig.r),
                s: hex32(&sig.s),
                x: hex32(&pk.x),
                y: hex32(&pk.y),
            };
            println!("{}", serde_json::to_string_pretty(&v)?);
        }
        Cmd::Verify { file } => {
            let bytes = std::fs::read(&file).with_context(|| format!("reading {}", file.display()))?;
            let v: Vector = serde_json::from_str(&decode_text(&bytes)?)
                .with_context(|| format!("parsing {}", file.display()))?;
            let ok = verify_p256(
                &parse32(&v.digest)?,
                &Signature { r: parse32(&v.r)?, s: parse32(&v.s)? },
                &PublicKey { x: parse32(&v.x)?, y: parse32(&v.y)? },
            );
            println!("{}", if ok { "OK" } else { "INVALID" });
            if !ok {
                std::process::exit(1);
            }
        }
        Cmd::Key { cmd } => run_key(cmd)?,
        Cmd::Account { cmd } => match cmd {
            AccountCmd::Status { agent } => {
                let text = session(&agent).await?.status().await?;
                // #834: read at one block, and printed once that block is known to have stayed
                decision::all_stand().await?;
                print!("{text}");
            }
            AccountCmd::Fund { agent, wei } => {
                let s = session(&agent).await?;
                let amount: U256 = wei.parse().context("--wei")?;
                let tx = s.fund(amount).await?;
                println!("funded {} with {amount} wei: tx {tx}", s.account);
            }
            AccountCmd::Create { agent } => {
                let s = session(&agent).await?;
                let tx = s.create().await?;
                println!("created {}: tx {tx}", s.account);
            }
            AccountCmd::InitData { agent } => {
                let s = session(&agent).await?;
                let (staker, init_code, owed) = (s.factory_staker().await?, s.init_code().await?, s.creation_allowances().await?);
                // #834: read at one block, and printed once that block is known to have stayed
                decision::all_stand().await?;
                println!("account:  {}", s.account);
                println!("factory:  {}", s.dep.kernel_factory);
                if let Some(staker) = staker {
                    println!("staker:   {staker}");
                }
                println!("salt:     {}", s.cfg.salt()?);
                println!("initData: {}", s.init_data()?);
                println!("initCode: {init_code}");
                // what the creation does not give (AK8-13): the mandate's allowances
                for owed in owed {
                    println!("allowance: {owed}");
                }
            }
        },
        Cmd::Op { cmd } => match cmd {
            OpCmd::Send { agent, target, wei, data, root, sponsored, json, nonce, safe_nonce } => {
                let s = session(&agent).await?;
                let value: U256 = wei.parse().context("--wei")?;
                let data = Bytes::from(hex::decode(data.trim_start_matches("0x")).context("--data")?);
                let nonce = nonce.map(|n| n.parse::<U256>()).transpose().context("--nonce")?;
                let safe_nonce = safe_nonce.map(|n| n.parse::<U256>()).transpose().context("--safe-nonce")?;
                let inc = op_send(&s, (target, value, data), root, sponsored, nonce, safe_nonce).await?;
                if json {
                    println!("{}", included_json(&s, &inc));
                } else {
                    println!("included: tx {} (block {}, {} gas)", inc.tx, inc.block, inc.gas_used);
                }
            }
            OpCmd::Batch { agent, calls, allowances, root, sponsored, json, nonce } => {
                let s = session(&agent).await?;
                let nonce = nonce.map(|n| n.parse::<U256>()).transpose().context("--nonce")?;
                let batch = chain::batch_calls(&calls, &allowances)?;
                eprintln!("batch:          {} call(s) in one operation", batch.len());
                let inc = s.send_batch(batch, root, sponsored, nonce).await?;
                if json {
                    println!("{}", included_json(&s, &inc));
                } else {
                    println!("included: tx {} (block {}, {} gas)", inc.tx, inc.block, inc.gas_used);
                }
            }
        },
        Cmd::Owner { cmd } => match cmd {
            OwnerCmd::Status { agent } => session(&agent).await?.owner_status().await?,
            #[cfg(feature = "hybrid-experimental")]
            OwnerCmd::Hybrid { agent, as_recovery, back, sponsored } => {
                if back {
                    let inc = session(&agent).await?.owner_hybrid_back(sponsored).await?;
                    println!("owner and recovery moved back to P-256: tx {} (block {}, {} gas)", inc.tx, inc.block, inc.gas_used);
                } else if as_recovery {
                    let inc = session(&agent).await?.owner_hybrid_handover(sponsored).await?;
                    println!("the account handed to the owner's new pair: tx {} (block {}, {} gas)", inc.tx, inc.block, inc.gas_used);
                } else {
                    let inc = session(&agent).await?.owner_hybrid(sponsored).await?;
                    println!("owner and recovery moved to pairs: tx {} (block {}, {} gas)", inc.tx, inc.block, inc.gas_used);
                }
            }
            OwnerCmd::AddRecovery { agent, sponsored } => {
                let s = session(&agent).await?;
                let spec = s.cfg.recovery.as_ref().context("the config has no `recovery` key")?;
                let key = match spec {
                    agent::KeySpec::Keyfile(path) => keyfile::public_key(path)?,
                    other => agent::open_signer(other, agent::Role::Recovery)?.public_key()?,
                };
                let inc = s.add_recovery(&key, sponsored).await?;
                println!("recovery key installed: tx {} (block {}, {} gas)", inc.tx, inc.block, inc.gas_used);
            }
            OwnerCmd::ReplaceRecovery { agent, skip_key_check, sponsored } => {
                let s = session(&agent).await?;
                let spec = s.cfg.recovery.as_ref().context("the config has no `recovery` key")?;
                let key = match spec {
                    agent::KeySpec::Keyfile(path) => keyfile::public_key(path)?,
                    other => agent::open_signer(other, agent::Role::Recovery)?.public_key()?,
                };
                eprintln!("new recovery key: {}", chain::key_text(&key, "                  "));
                if skip_key_check {
                    eprintln!("the new recovery key is not opened here (--skip-key-check): that it can sign is not shown");
                } else {
                    let signer = agent::open_signer(spec, agent::Role::Recovery)
                        .context("the new recovery key does not open; nothing sent (--skip-key-check leaves it unopened)")?;
                    check_signer("the new recovery key".into(), signer.as_ref())
                        .context("nothing sent (--skip-key-check leaves the key unopened)")?;
                }
                let inc = s.replace_recovery(&key, sponsored).await?;
                println!("recovery key replaced: tx {} (block {}, {} gas)", inc.tx, inc.block, inc.gas_used);
            }
            OwnerCmd::AddVouchers { agent, sponsored } => {
                let inc = session(&agent).await?.add_vouchers(sponsored).await?;
                println!("validator of vouchers installed: tx {} (block {}, {} gas)", inc.tx, inc.block, inc.gas_used);
            }
            OwnerCmd::RemoveVouchers { agent, sponsored } => {
                let inc = session(&agent).await?.remove_vouchers(sponsored).await?;
                println!("validator of vouchers removed: tx {} (block {}, {} gas)", inc.tx, inc.block, inc.gas_used);
            }
            OwnerCmd::RemoveRecovery { agent, leave_no_recovery, earlier: Some(earlier), sponsored } => {
                let s = session(&agent).await?;
                let inc = s.remove_earlier_recovery(earlier, leave_no_recovery, sponsored).await?;
                println!(
                    "recovery key removed from the earlier validator {earlier}: tx {} (block {}, {} gas)",
                    inc.tx, inc.block, inc.gas_used
                );
            }
            OwnerCmd::RemoveRecovery { agent, leave_no_recovery, earlier: None, sponsored } => {
                if !leave_no_recovery {
                    bail!(
                        "this leaves the account without a recovery key: losing the owner key then loses the account. \
                         To put another key in its place use `owner replace-recovery`; to go on, add --leave-no-recovery"
                    );
                }
                let s = session(&agent).await?;
                let inc = s.remove_recovery(sponsored).await?;
                println!("recovery key removed, none installed: tx {} (block {}, {} gas)", inc.tx, inc.block, inc.gas_used);
            }
            OwnerCmd::Recover { agent, start: true, validator, .. } => {
                let mut s = session(&agent).await?;
                s.recovery_validator = validator;
                let started = s.start_recovery().await?;
                match started.tx {
                    Some(tx) => {
                        println!("the recovery is on record: tx {tx}");
                        for line in s.recovery_lines(started.validator).await? {
                            println!("{line}");
                        }
                    }
                    None => println!(
                        "no gas wallet is configured, so nothing was sent. Any wallet can send this call, and the delay of {} runs from its block:\n\
                         to:   {}\ndata: {}",
                        owner_core::review::span_text(started.delay),
                        started.validator,
                        started.data
                    ),
                }
            }
            OwnerCmd::Recover { agent, sponsored, validator, .. } => {
                let mut s = session(&agent).await?;
                s.recovery_validator = validator;
                let inc = s.recover(sponsored).await?;
                println!("the recovery key is root now: tx {}; next, `owner set-root --as-recovery` to a new owner device (--to-phone <label>, or --not-a-phone)", inc.tx);
            }
            OwnerCmd::SetRoot {
                agent,
                validator,
                public_key,
                retire,
                as_recovery,
                expect_fingerprint,
                to_phone,
                not_a_phone,
                new_key,
                proof_timeout,
                no_proof_of_possession,
                sponsored,
            } => {
                // before anything is read, built or asked of a key (issue #38)
                if to_phone.is_none() && !not_a_phone {
                    bail!(
                        "say what the new key is: --to-phone <label> when it is a phone's key (the phone then shows that it holds \
                         the key, before anything is signed or sent), or --not-a-phone for any other key. Root handed to a key \
                         nobody holds takes the account with it. Nothing built, nothing sent"
                    );
                }
                let local = new_key.as_deref().map(open_key_spec).transpose()?;
                let key = match (&public_key, &local) {
                    (Some(pasted), _) => {
                        let (x, y) = pasted.split_once(',').context("--public-key x,y")?;
                        hw_signer::PublicKey { x: agent::parse32(x.trim())?, y: agent::parse32(y.trim())? }
                    }
                    (None, Some(signer)) => signer.public_key()?,
                    (None, None) => bail!("--public-key x,y"),
                };
                if !hw_signer::valid_public_key(&key) {
                    bail!("--public-key is not a point on P-256; a handover to it would lose the account");
                }
                let fp = owner_core::fingerprint::fingerprint(&key);
                if let Some(signer) = &local {
                    let held = signer.public_key()?;
                    if held != key {
                        bail!(
                            "--new-key is the key {}, and --public-key names {fp}: which of the two does the root go to? Nothing sent",
                            owner_core::fingerprint::fingerprint(&held)
                        );
                    }
                }
                if let Some(expected) = &expect_fingerprint {
                    if !expected.eq_ignore_ascii_case(&fp) {
                        bail!("--public-key has fingerprint {fp}, not the expected {expected}: not the key the owner saw; nothing sent");
                    }
                }
                let s = session(&agent).await?;
                s.new_root_stands_apart(&key)?;
                eprintln!("new root key:   fingerprint {fp}");
                if let Some(label) = &to_phone {
                    // a handover to a phone waits for the phone to show the key (design §2.2): nothing is
                    // signed or sent before that
                    phone::prove_possession(label, s.dep.chain_id, s.account, &key).context("nothing sent")?;
                    eprintln!("phone:          holds the key {fp} (signed a fresh digest)");
                } else if no_proof_of_possession {
                    eprintln!(
                        "WARNING: no proof of possession (--no-proof-of-possession). The root goes to the key {fp} although \
                         that key has not signed anything. If nobody can sign with it — the private key is lost, was never \
                         made, or is on a device that no longer works — the account goes with it, unless a recovery key \
                         is installed and under control."
                    );
                } else {
                    // any other key shows the same before anything is signed or sent (issue #51)
                    let challenge =
                        possession::Challenge::new(s.dep.chain_id, s.account, &key, std::time::Duration::from_secs(proof_timeout))?;
                    match &local {
                        Some(signer) => {
                            let proof = challenge.prove(signer.as_ref()).context("nothing sent")?;
                            challenge.verify(&proof, possession::now()?).context("nothing sent")?;
                        }
                        None => ask_for_proof(&challenge, proof_timeout)?,
                    }
                    eprintln!("new key:        holds the key {fp} (signed a fresh challenge)");
                }
                // the device is free again before the current root key signs: both may be on one token
                drop(local);
                let inc = s.set_root(validator, &key, retire, as_recovery, sponsored).await?;
                println!("root handed to {validator}: tx {} (block {}, {} gas)", inc.tx, inc.block, inc.gas_used);
            }
        },
        Cmd::Permission { cmd } => match cmd {
            PermissionCmd::Revoke { agent, id, old_config, from_block, leave_unread_allowances, sponsored, dry_run } => {
                let s = session(&agent).await?;
                let old = old_config.as_deref().map(AgentConfig::load).transpose()?.map(|c| c.0);
                let unread = chain::Unread { from_block, leave: leave_unread_allowances };
                if dry_run {
                    let call = s.revoke_calldata(parse_permission_id(&id)?, old.as_ref(), unread).await?;
                    // #834: a call for another hand to sign is of a block that stayed
                    decision::all_stand().await?;
                    println!("account:  {}", s.account);
                    println!("callData: {call}");
                    return Ok(());
                }
                let inc = s.revoke_permission(parse_permission_id(&id)?, old.as_ref(), sponsored, unread).await?;
                println!("revoked permission {id}: tx {} (block {}, {} gas)", inc.tx, inc.block, inc.gas_used);
            }
            PermissionCmd::Show { agent, check, installed, from_block } => {
                let s = session(&agent).await?;
                let (text, mut differ) = s.permission_text(installed).await?;
                let mut text = text;
                if installed {
                    let (more_text, more) = s.installed_text(from_block).await?;
                    text.push_str(&more_text);
                    differ = differ.saturating_add(more);
                }
                // #834: the block it was read at is still the chain's, or there is no verdict
                decision::all_stand().await?;
                print!("{text}");
                // for a script (#405): 2 says the chain was read and is not as the config says, where
                // an error, the chain not read among them, is 1. A pause is a state the owner or the
                // guardian set, not a difference from the config.
                if check && differ > 0 {
                    eprintln!("check:          {differ} line(s) where the chain is not as the config says");
                    std::process::exit(2);
                }
            }
            PermissionCmd::Read { account, permission, agent_id, registry, registration, rpc, env_file, from_block, json } => {
                let env = match rpc {
                    Some(url) => Env::of_rpc(url, env_file.as_deref())?,
                    None => Env::chain_only(env_file.as_deref())?,
                };
                let found = match (agent_id, account, permission) {
                    (Some(agent_id), _, _) => {
                        let given = match &registration {
                            Some(path) => Some((path.display().to_string(), std::fs::read(path).with_context(|| format!("reading {}", path.display()))?)),
                            None => None,
                        };
                        let given = given.as_ref().map(|(place, bytes)| (place.as_str(), bytes.as_slice()));
                        read::read_agent(&env.reader()?, registry, agent_id, given, from_block).await?
                    }
                    (None, Some(account), Some(permission)) => read::read(&env.reader()?, account, parse_permission_id(&permission)?, from_block).await?,
                    _ => bail!("permission read takes --account with --permission, or --agent-id"),
                };
                // #834: the block it was read at is still the chain's, or there is no verdict
                decision::all_stand().await?;
                if json {
                    println!("{}", serde_json::to_string_pretty(&found.json)?);
                } else {
                    print!("{}", found.text);
                }
                // for a script: 2 says the chain was read and something is not established, where
                // an error, the chain not read among them, is 1
                if !found.not_established.is_empty() {
                    eprintln!("read:           {} thing(s) not established", found.not_established.len());
                    std::process::exit(2);
                }
            }
            PermissionCmd::Review { agent, from_block, out, close_payees } => {
                let s = session(&agent).await?;
                print!("{}", s.review_text(from_block, &agent.agent, out.as_deref(), close_payees).await?);
            }
            PermissionCmd::Spent { agent, alert_at } => {
                let s = session(&agent).await?;
                let (text, most) = s.spent_text().await?;
                decision::all_stand().await?;
                print!("{text}");
                // for a script: 2 says a budget's share is at or over the line, where an error is 1
                if let Some(at) = alert_at {
                    if most >= alloy::primitives::U256::from(at) {
                        eprintln!("alert:          a budget is {most}% spent, at or over {at}%");
                        std::process::exit(2);
                    }
                }
            }
            PermissionCmd::Add { agent, sponsored, dry_run } => {
                let s = session(&agent).await?;
                // An unpinned config derives the account from its mandate, which
                // then is not the account's: pin it first. An account made from
                // the owner's key alone is derived from that key only.
                if !s.pinned && !s.cfg.owner_key_only() {
                    bail!("pin the deployed account in the config (\"account\": \"0x…\") before adding a permission");
                }
                if dry_run {
                    let call = s.add_calldata().await?;
                    decision::all_stand().await?;
                    println!("account:  {}", s.account);
                    println!("callData: {call}");
                    return Ok(());
                }
                let inc = s.add_permission(sponsored).await?;
                println!(
                    "added permission {} (valid {} … {}): tx {} (block {}, {} gas)",
                    s.cfg.permission_id,
                    s.cfg.policy.valid_after,
                    s.cfg.policy.valid_until,
                    inc.tx,
                    inc.block,
                    inc.gas_used
                );
            }
            PermissionCmd::Allowance { agent, sponsored } => {
                let s = session(&agent).await?;
                let inc = s.renew_allowances(sponsored).await?;
                println!("allowances set to one budget: tx {} (block {}, {} gas)", inc.tx, inc.block, inc.gas_used);
            }
            PermissionCmd::Guardian { agent, id, guardian, sponsored } => {
                let s = session(&agent).await?;
                let perm = match id { Some(id) => parse_permission_id(&id)?, None => s.cfg.permission_id()? };
                let who = if guardian == "none" { Address::ZERO } else { guardian.parse().context("--guardian: an address or `none`")? };
                let inc = s.set_guardian(perm, who, sponsored).await?;
                let named = if who.is_zero() { "none".to_string() } else { who.to_string() };
                println!("guardian of {perm}: {named}: tx {} (block {}, {} gas)", inc.tx, inc.block, inc.gas_used);
            }
            PermissionCmd::Pause { agent, id, module, lift, sponsored } => {
                let s = session(&agent).await?;
                let perm = match id { Some(id) => parse_permission_id(&id)?, None => s.cfg.permission_id()? };
                let inc = s.pause_module(perm, module, !lift, sponsored).await?;
                let done = if lift { "pause lifted" } else { "paused" };
                println!("{module} in {perm}: {done}: tx {} (block {}, {} gas)", inc.tx, inc.block, inc.gas_used);
            }
            PermissionCmd::Rotate { agent, old_id, old_config, no_carry, guardian, paused, add_payee, add_payees, from_block, leave_unread_allowances, sponsored, dry_run } => {
                let unread = chain::Unread { from_block, leave: leave_unread_allowances };
                let brakes = chain::Brakes::parse(guardian.as_deref(), paused.as_deref())?;
                let old = old_config.as_deref().map(AgentConfig::load).transpose()?.map(|c| c.0);
                // `--add-payee` and `--add-payees`: the widened config is what is rotated to, and written once that is on chain
                let mut adding = add_payee
                    .chunks(2)
                    .map(|pair| match pair {
                        [token, payee] => Ok(agent::NewPayee { token: *token, payee: *payee, name: None }),
                        _ => bail!("--add-payee takes a token and an address"),
                    })
                    .collect::<Result<Vec<_>>>()?;
                if let Some(file) = &add_payees {
                    let text = std::fs::read(file).with_context(|| format!("reading {}", file.display()))?;
                    adding.extend(agent::new_payees(&text).with_context(|| format!("--add-payees {}", file.display()))?);
                }
                let widened = if adding.is_empty() {
                    None
                } else {
                    let read = std::fs::read(&agent.agent).with_context(|| format!("reading {}", agent.agent.display()))?;
                    let pairs: Vec<(Address, Address)> = adding.iter().map(|e| (e.token, e.payee)).collect();
                    let text = agent::with_payees(&read, &pairs)?;
                    // what the rotation adds, before anything is signed; a name is the file's word, in quotes
                    for e in &adding {
                        let named = e.name.as_ref().map_or(String::new(), |name| format!(" (named {name:?} in the file: its word, not checked)"));
                        eprintln!("adds:           payee {} -> {}{named}", e.token, e.payee);
                    }
                    Some((read, text))
                };
                let s = match &widened {
                    Some((_, text)) => session_with(&agent, AgentConfig::parse(text)?).await?,
                    None => session(&agent).await?,
                };
                // An unpinned config derives the account from its mandate, which
                // then is not the account's: pin it first. An account made from
                // the owner's key alone is derived from that key only.
                if !s.pinned && !s.cfg.owner_key_only() {
                    bail!("pin the deployed account in the config (\"account\": \"0x…\") before rotating");
                }
                if dry_run {
                    let call = s.rotate_calldata(parse_permission_id(&old_id)?, old.as_ref(), !no_carry, &brakes, unread).await?;
                    decision::all_stand().await?;
                    println!("account:  {}", s.account);
                    println!("callData: {call}");
                    return Ok(());
                }
                let inc = s.rotate_permission(parse_permission_id(&old_id)?, old.as_ref(), !no_carry, &brakes, sponsored, unread).await?;
                println!(
                    "rotated {old_id} -> {}: tx {} (block {}, {} gas)",
                    s.cfg.permission_id, inc.tx, inc.block, inc.gas_used
                );
                if let Some((read, text)) = widened {
                    agent::rewrite_config(&agent.agent, &read, &text).with_context(|| {
                        let added: Vec<String> = adding.iter().map(|e| format!("{} to the payee list of {}", e.payee, e.token)).collect();
                        format!("the rotation is on chain, and {} does not hold it: add {} there by hand", agent.agent.display(), added.join(", "))
                    })?;
                    for e in &adding {
                        println!("config:         {} written: {} added to the payee list of {}", agent.agent.display(), e.payee, e.token);
                    }
                }
            }
        },
        Cmd::Paymaster { cmd } => match cmd {
            PaymasterCmd::Deposit { agent, wei } => {
                let s = session(&agent).await?;
                let amount: U256 = wei.parse().context("--wei")?;
                let tx = s.paymaster_deposit(amount).await?;
                println!("deposited {amount} wei for the paymaster: tx {tx}");
            }
            PaymasterCmd::Sponsor { agent, budget, max_per_op, revoke } => {
                let s = session(&agent).await?;
                let (budget, max_per_op) = if revoke { (0, 0) } else { (budget, max_per_op) };
                if !revoke && (budget == 0 || max_per_op == 0) {
                    bail!("give --budget and --max-per-op in wei (or --revoke)");
                }
                let tx = s.sponsor(budget, max_per_op).await?;
                if revoke {
                    println!("delisted {}: tx {tx}", s.account);
                } else {
                    println!("sponsored {} (gas budget {budget} wei, max {max_per_op} wei per op): tx {tx}", s.account);
                }
            }
            PaymasterCmd::Stake { agent, wei, unstake_delay_sec } => {
                let s = session(&agent).await?;
                let amount: U256 = wei.parse().context("--wei")?;
                let tx = s.paymaster_stake(amount, unstake_delay_sec).await?;
                println!("staked {amount} wei (unstake delay {unstake_delay_sec}s): tx {tx}");
            }
        },
        Cmd::X402 { cmd } => match cmd {
            X402Cmd::Fetch { agent, url, method, data, data_file, option, max_amount, sponsored, timeout, record } => {
                let data = match data_file {
                    Some(file) => Some(std::fs::read_to_string(&file).with_context(|| format!("--data-file {}", file.display()))?),
                    None => data,
                };
                let request = x402::Request::new(&url, method.as_deref(), data)?;
                let s = session(&agent).await?;
                let max = max_amount.map(|m| m.parse::<U256>()).transpose().context("--max-amount")?;
                // the person names the URL here: any address, the whole body, and the first request
                // follows redirects. The paid one follows none: the payment goes where the price was asked
                let timeout = std::time::Duration::from_secs(timeout);
                let http = request.client(timeout)?;
                let paid = s.x402_fetch(&http, &gateway::client(timeout)?, None, &request, option, within_max(max), sponsored, record.as_deref()).await?;
                eprintln!("status:         {}", paid.status);
                if let Some(a) = &paid.authorization {
                    eprintln!("authorization:  nonce {} (valid before {})", a.nonce, a.valid_before);
                }
                if let Some(r) = &paid.settlement {
                    eprintln!("settlement:     {}", x402::json_line(r));
                }
                // registered and not known to be paid (#405, #417): the exit code alone does not
                // say that the amount is booked, or what returns it. The token is what was asked.
                if let Some(a) = paid.paid_unreported() {
                    eprintln!(
                        "settled:        the token shows the authorization as used, though the server reported no successful \
                         settlement: for {} of {} the charge stays; nothing to reclaim, and nothing to pay again",
                        a.value, a.token
                    );
                }
                if let Some((a, why)) = paid.booked() {
                    eprintln!(
                        "booked:         {why}: {} of {} stay booked against the mandate. If the server does not settle, \
                         `x402 reclaim` returns them to the budget once the chain's time passes {}",
                        a.value, a.token, a.valid_before
                    );
                    // a settlement reported and not shown may still arrive: paying again would pay twice
                    if paid.reported_settled() {
                        eprintln!(
                            "                do not pay for this a second time: the settlement may still arrive. `x402 reclaim` \
                             lists it as settled once the token shows it"
                        );
                    }
                }
                // refused as a bad signature, which the account itself accepted (#435), the facilitator's
                // own wallet short of gas (x402-foundation/x402#4702), or an offer beside an answer that
                // is not a 402, not paid (C5)
                if let Some(note) = paid.note() {
                    eprintln!("note:           {note}");
                }
                println!("{}", paid.body);
                if paid.failed() {
                    std::process::exit(1);
                }
            }
            X402Cmd::Quote { agent, url, method, data, data_file, max_amount, timeout, json } => {
                let data = match data_file {
                    Some(file) => Some(std::fs::read_to_string(&file).with_context(|| format!("--data-file {}", file.display()))?),
                    None => data,
                };
                let request = x402::Request::new(&url, method.as_deref(), data)?;
                let s = session(&agent).await?;
                let max = max_amount.map(|m| m.parse::<U256>()).transpose().context("--max-amount")?;
                // the client of `x402 fetch`'s first request: it follows redirects, so the quote is of the URL a payment would go to
                let http = request.client(std::time::Duration::from_secs(timeout))?;
                let quote = s.x402_quote(&http, &request, within_max(max)).await?;
                if json {
                    println!("{}", quote.json());
                } else {
                    quote.lines().iter().for_each(|line| println!("{line}"));
                }
            }
            X402Cmd::Reclaim { agent, from_block, sponsored } => {
                let s = session(&agent).await?;
                let x402::Reclaim { done, kept, blocks: (from, to), chain_time, unread: _, cut_short } = s.x402_reclaim(from_block, sponsored).await?;
                // each registration found and left, with its reason (#405)
                for (a, why) in &kept {
                    let what = format!("{} of {} to {}, nonce {}", a.value, a.token, a.to, a.nonce);
                    match why {
                        x402::Kept::Settled => println!("settled:        {what}: used or cancelled at the token, the charge stays; nothing to reclaim"),
                        x402::Kept::NotExpired => println!(
                            "not expired:    {what}: valid before {}, and the chain's latest block is at {chain_time} ({} s short; the chain's time moves with its blocks)",
                            a.valid_before,
                            a.valid_before.saturating_sub(U256::from(chain_time))
                        ),
                        x402::Kept::Silent => println!("not known:      {what}: the token does not say whether it was used, and the policy returns nothing without its word"),
                    }
                }
                // the blocks looked at, so that 0 is not read as "nothing is booked" (issue #116)
                let older = if from_block.is_none() {
                    format!(" (the last {}; an older registration needs --from-block, the block `x402 fetch` printed)", x402::RECLAIM_WINDOW)
                } else {
                    String::new()
                };
                println!("reclaimed {} expired authorization(s), looking at blocks {from} to {to}{older}", done.len());
                // what the events show was returned; the rest was not looked for, and a script has to see it
                if let Some(why) = cut_short {
                    bail!("the search for registrations of the account's failed operations did not end, and one such may still be booked: {why}");
                }
            }
            X402Cmd::Payments { agent, from_block, json, csv, record } => {
                let s = session(&agent).await?;
                let found = s.x402_payments(from_block, record.as_deref()).await?;
                // the sums first: one that does not fit is an error before anything is printed
                let summary = found.summary(s.account, from_block.is_some())?;
                if json {
                    println!("{}", found.json(s.account, s.dep.chain_id)?);
                } else if csv {
                    // the rows alone on stdout, for the program that reads them
                    print!("{}", found.csv());
                    summary.iter().for_each(|line| eprintln!("{line}"));
                } else {
                    found.rows.iter().for_each(|p| println!("{}", p.line()));
                    summary.iter().for_each(|line| println!("{line}"));
                }
            }
        },
        Cmd::Order { cmd } => match cmd {
            OrderCmd::Sell { agent, venue, sell, buy, sell_amount, buy_amount, valid_for, sponsored } => {
                let s = session(&agent).await?;
                let sell_amount = sell_amount.parse::<U256>().context("--sell-amount")?;
                let buy_amount = buy_amount.parse::<U256>().context("--buy-amount")?;
                let placed = s.order_sell(venue, sell, buy, sell_amount, buy_amount, valid_for, sponsored).await?;
                eprintln!("order digest:   {}", placed.digest);
                eprintln!("not sent to any order book: the order is live once one has it");
                eprintln!("charged to the token's budget now, filled or not: an order's charge is not given back, {RENEWS}");
                println!("{}", placed.json());
            }
            OrderCmd::Swap { agent, venue, sell, buy, sell_amount, buy_amount, fee, sponsored } => {
                let s = session(&agent).await?;
                let sell_amount = sell_amount.parse::<U256>().context("--sell-amount")?;
                let buy_amount = buy_amount.parse::<U256>().context("--buy-amount")?;
                let swapped = s.order_swap(venue, sell, buy, sell_amount, buy_amount, fee, sponsored).await?;
                eprintln!("swapped:        tx {} (block {})", swapped.tx, swapped.block);
                eprintln!("charged to the token's budget: the amount sold; {RENEWS}");
                println!("{}", swapped.json());
            }
            OrderCmd::Call { agent, venue, data, allowances, sponsored, nonce } => {
                let s = session(&agent).await?;
                let nonce = nonce.map(|n| n.parse::<U256>()).transpose().context("--nonce")?;
                let called = s.order_call(venue, data, &allowances, sponsored, nonce).await?;
                eprintln!("called:         tx {} (block {})", called.tx, called.block);
                if !called.charged.is_zero() {
                    eprintln!("charged to the token's budget: {} of {}; {RENEWS}", called.charged, called.token);
                }
                println!("{}", called.json());
            }
            OrderCmd::Vouch { agent, venue, order } => {
                let s = session(&agent).await?;
                let (digest, signature) = s.order_vouch(venue, order).await?;
                println!("{}", serde_json::json!({"digest": digest.to_string(), "signature": signature.to_string()}));
            }
            OrderCmd::AppData { app_code, partner_fee_bps, partner_fee_recipient, register, timeout } => {
                let fee = match (partner_fee_bps, partner_fee_recipient) {
                    (Some(bps), Some(recipient)) => Some((bps, recipient)),
                    (None, None) => None,
                    _ => bail!("a partner fee is --partner-fee-bps and --partner-fee-recipient together: how much, and who receives it"),
                };
                let document = owner_core::app_data::build(&app_code, fee).map_err(|e| anyhow::anyhow!("{e}"))?;
                let hash = owner_core::app_data::hash(&document);
                let read = owner_core::app_data::read(&document).map_err(|e| anyhow::anyhow!("{e}"))?;
                eprintln!("document:       {document}");
                eprintln!("appData:        {hash} (Keccak-256 of the document's bytes, as CoW computes it)");
                eprintln!("application:    {app_code}");
                match read.partner_fees.first() {
                    Some(fee) => eprintln!("partner fee:    {}", fee.text()),
                    None => eprintln!("partner fee:    none"),
                }
                if fee.is_some_and(|(bps, _)| bps > 100) {
                    eprintln!("                CoW's own widget takes a partner fee of at most 100 basis points, and its order book applies a cap of its own");
                }
                if let Some(order_book) = register {
                    let http = gateway::client(std::time::Duration::from_secs(timeout))?;
                    let stored = order::register_app_data(&http, &order_book, &document).await?;
                    let how = if stored == order::Stored::New { "taken" } else { "already there" };
                    eprintln!("registered:     {how} at {order_book}, and read back: the same bytes");
                } else {
                    eprintln!("not registered with any order book: with the document in the config, `order sell` prints it in the order");
                }
                eprintln!("in the config, both go into the CoW Swap venue; a mandate pins the hash, so an installed one is rotated to it");
                println!("{}", serde_json::json!({"appData": hash.to_string(), "appDataDocument": document}));
            }
        },
        Cmd::Identity { cmd } => match cmd {
            IdentityCmd::Register { agent, registry, uri, sponsored, dry_run } => {
                let s = session(&agent).await?;
                print!("{}", identity::register(&s, registry, uri.as_deref(), dry_run, sponsored).await?);
            }
            IdentityCmd::Uri { agent, registry, agent_id, uri, file, sponsored, dry_run } => {
                let uri = match (uri, file) {
                    (Some(uri), None) => uri,
                    (None, Some(path)) => identity::data_uri(&std::fs::read(&path).with_context(|| format!("reading {}", path.display()))?)?,
                    _ => bail!("give the URI (--uri) or the registration file that the URI is to carry (--file), one of the two"),
                };
                let s = session(&agent).await?;
                print!("{}", identity::set_uri(&s, registry, agent_id, &uri, dry_run, sponsored).await?);
            }
            IdentityCmd::File { agent, registry, agent_id, name, description, image, service, out } => {
                let s = session(&agent).await?;
                let registration = match (agent_id, registry) {
                    (Some(id), Some(registry)) => Some((id, registry)),
                    (None, None) => None,
                    _ => bail!("--agent-id and --registry go together: a registration is an agent's id in a registry"),
                };
                let file = identity::file(&s, &identity::FileArgs { name, description, image, services: service, registration }).await?;
                let text = format!("{}\n", serde_json::to_string_pretty(&file)?);
                match out {
                    Some(path) => {
                        std::fs::write(&path, &text).with_context(|| format!("writing {}", path.display()))?;
                        println!("registration file of {} written to {} ({} bytes)", s.account, path.display(), text.len());
                    }
                    None => print!("{text}"),
                }
            }
            IdentityCmd::Wallet { agent, registry, agent_id, deadline } => {
                let s = session(&agent).await?;
                identity::wallet(&s, registry, agent_id, deadline).await?;
            }
            IdentityCmd::Feedback {
                agent,
                registry,
                reputation,
                agent_id,
                payment,
                value,
                decimals,
                tag1,
                tag2,
                endpoint,
                from_block,
                uri,
                out,
                sponsored,
                dry_run,
            } => {
                let s = session(&agent).await?;
                let said = identity::Said { value, decimals, tag1, tag2, endpoint };
                let args = identity::FeedbackArgs { registry, reputation, agent_id, said, payment, from_block, uri, out, dry_run, sponsored };
                print!("{}", identity::feedback(&s, &args).await?);
            }
        },
        Cmd::Gateway { cmd } => match cmd {
            GatewayCmd::Deposit { agent, venue, token, amount, sponsored } => {
                let s = session(&agent).await?;
                let amount = amount.parse::<U256>().context("the amount")?;
                let done = s.gateway_deposit(venue, token, amount, sponsored).await?;
                eprintln!("deposited:      tx {}; not charged: the funds stay the account's, in Circle's wallet", done["tx"].as_str().unwrap_or_default());
                eprintln!("counted:        {}", done["counted"].as_str().unwrap_or_default());
                println!("{done}");
            }
            GatewayCmd::Transfer { agent, circle, venue, token, to_domain, to, amount, max_fee, vouch_for, dry_run, sponsored } => {
                let s = session(&agent).await?;
                let asked = gateway::TransferAsked {
                    decoder: venue,
                    token,
                    to_domain,
                    to,
                    amount: amount.parse::<U256>().context("--amount")?,
                    max_fee: max_fee.map(|f| f.parse::<U256>()).transpose().context("--max-fee")?,
                    vouch_for,
                    dry_run,
                    sponsored,
                };
                let http = gateway::client(std::time::Duration::from_secs(circle.timeout))?;
                let done = s.gateway_transfer(&http, &circle.api, &asked).await?;
                if dry_run {
                    eprintln!("dry run:        nothing registered, signed or sent");
                } else {
                    eprintln!("attested:       transfer {} (spec {}); mint it on the destination with `gateway mint`", done["transferId"], done["transferSpecHash"].as_str().unwrap_or_default());
                    eprintln!("charged to the token's budget: the amount and the fee cap; {RENEWS}");
                }
                println!("{done}");
            }
            GatewayCmd::Mint { agent, attestation, signature, spec_hash, sponsored } => {
                let s = session(&agent).await?;
                let done = s.gateway_mint(attestation, signature, spec_hash, sponsored).await?;
                eprintln!("minted:         tx {}", done["tx"].as_str().unwrap_or_default());
                println!("{done}");
            }
            GatewayCmd::Balance { agent, circle, venue } => {
                let s = session(&agent).await?;
                let http = gateway::client(std::time::Duration::from_secs(circle.timeout))?;
                println!("{}", s.gateway_balance(&http, &circle.api, venue).await?);
            }
            GatewayCmd::Status { agent, circle, venue, id } => {
                let s = session(&agent).await?;
                let http = gateway::client(std::time::Duration::from_secs(circle.timeout))?;
                println!("{}", s.gateway_status(&http, &circle.api, venue, &id).await?);
            }
        },
        Cmd::Channel { cmd } => match cmd {
            ChannelCmd::Pay { agent, url, venue, method, data, data_file, option, max_amount, deposit, sponsored, timeout } => {
                let data = match data_file {
                    Some(file) => Some(std::fs::read_to_string(&file).with_context(|| format!("--data-file {}", file.display()))?),
                    None => data,
                };
                let request = x402::Request::new(&url, method.as_deref(), data)?;
                let s = session(&agent).await?;
                // as for `x402 fetch`: the paid request follows no redirect
                let timeout = std::time::Duration::from_secs(timeout);
                let http = request.client(timeout)?;
                let asked = channel::Paying { venue, option, max_amount, deposit, sponsored };
                let (status, body) = s.channel_pay(&http, &gateway::client(timeout)?, &request, &asked).await?;
                eprintln!("status:         {status}");
                println!("{body}");
                if !(200..300).contains(&status) {
                    bail!("the request was answered with {status}");
                }
            }
            ChannelCmd::Show { agent, venue, from_block } => {
                let shown = session(&agent).await?.channel_show(venue, from_block).await?;
                // #834: read at one block, and printed once that block is known to have stayed
                decision::all_stand().await?;
                println!("{shown}");
            }
            ChannelCmd::Withdraw { agent, venue, channel, amount, from_block, as_owner, sponsored } => {
                let asked = channel::Withdrawing { venue, channel, amount, from_block, as_owner, sponsored };
                println!("{}", session(&agent).await?.channel_withdraw(&asked).await?);
            }
        },
        Cmd::Job { cmd } => {
            let number = |job: String| job.parse::<U256>().with_context(|| format!("the job's number: `{job}`"));
            let pinned = |nonce: Option<String>| nonce.map(|n| n.parse::<U256>()).transpose().context("--nonce");
            let done = match cmd {
                JobCmd::Open { agent, venue, provider, evaluator, valid_for, description, sponsored, nonce } => {
                    let asked = job::Opening { venue, provider, evaluator, valid_for, description, sponsored, nonce: pinned(nonce)? };
                    let done = session(&agent).await?.job_open(asked).await?;
                    eprintln!("opened:         job {}; the provider sets its price at the escrow, then `job fund`", done["job"].as_str().unwrap_or_default());
                    done
                }
                JobCmd::Fund { agent, venue, job, amount, sponsored, nonce } => {
                    let (job, amount) = (number(job)?, amount.parse::<U256>().context("--amount")?);
                    let done = session(&agent).await?.job_fund(venue, job, amount, sponsored, pinned(nonce)?).await?;
                    eprintln!("funded:         job {job}: {} in escrow until its evaluator decides or it ends", done["paid"].as_str().unwrap_or_default());
                    eprintln!("charged to the token's budget: {amount}");
                    done
                }
                JobCmd::Refund { agent, venue, job, sponsored } => {
                    let done = session(&agent).await?.job_refund(venue, number(job)?, sponsored).await?;
                    eprintln!("taken back:     {}", done["returned"].as_str().unwrap_or_default());
                    match done["why"].as_str() {
                        None => eprintln!("its charge:     {} given back: to the token's total, and to its budget where the job was paid in this period", done["uncharged"].as_str().unwrap_or_default()),
                        Some(why) => eprintln!("its charge:     stays: {why}"),
                    }
                    done
                }
                JobCmd::Show { agent, venue, job } => {
                    let shown = session(&agent).await?.job_show(venue, number(job)?).await?;
                    // #834: read at one block, and printed once that block is known to have stayed
                    decision::all_stand().await?;
                    shown
                }
            };
            println!("{done}");
        }
        Cmd::Health { agent, owner_key, recovery_key, from_block } => {
            let cfg = AgentConfig::load(&agent.agent)?.0;
            // said before the session is opened: without it the session opens the agent key for its public half
            if cfg.agent_public_key.is_none() {
                bail!("`health` opens no key, and the config has no `agentPublicKey` to compare the chain with: add it, as `key show` prints it");
            }
            let s = Session::open(&Env::chain_only(agent.env_file.as_deref())?, cfg, &agent.agent).await?;
            let (text, findings) = s.health_text(owner_key.as_deref(), recovery_key.as_deref(), from_block).await?;
            // #834: the block it was read at is still the chain's, or there is no verdict
            decision::all_stand().await?;
            print!("{text}");
            if findings > 0 {
                eprintln!("health:         {findings} line(s) need the owner");
                std::process::exit(2);
            }
        }
        Cmd::Demo { agent, sponsored } => {
            let s = session(&agent).await?;
            let before = s.counter().await?;
            let data = Bytes::from(abi::IDemoCounter::incrementCall::SELECTOR.to_vec());
            let inc = s.send_op(s.dep.demo_counter, U256::ZERO, data, false, sponsored, None).await?;
            let after = s.counter_at(inc.block).await?;
            println!("included: tx {} (block {}, {} gas)", inc.tx, inc.block, inc.gas_used);
            println!("counter:  {before} -> {after}");
        }
        Cmd::Mcp { agent, env_file, max_wei, max_payments, fetch_timeout, allow_private_urls, x402_record } => {
            let limits = mcp::Limits::parse(max_wei, max_payments)?;
            let reach = mcp::Reach { timeout: std::time::Duration::from_secs(fetch_timeout), private: allow_private_urls };
            mcp::serve(agent, env_file, limits, reach, x402_record).await?
        }
    }
    Ok(())
}

/// Text from a file that may come from Windows PowerShell 5.1, whose `>`
/// writes UTF-16 LE with a byte-order mark: accept UTF-16 (either order) and
/// UTF-8 with or without a BOM.
fn decode_text(bytes: &[u8]) -> Result<String> {
    let utf16 = |be: bool| -> Result<String> {
        let units: Vec<u16> = bytes[2..]
            .chunks_exact(2)
            .map(|c| if be { u16::from_be_bytes([c[0], c[1]]) } else { u16::from_le_bytes([c[0], c[1]]) })
            .collect();
        String::from_utf16(&units).context("invalid UTF-16")
    };
    match bytes {
        [0xFF, 0xFE, ..] => utf16(false),
        [0xFE, 0xFF, ..] => utf16(true),
        [0xEF, 0xBB, 0xBF, rest @ ..] => Ok(std::str::from_utf8(rest).context("invalid UTF-8")?.to_owned()),
        _ => Ok(std::str::from_utf8(bytes).context("invalid UTF-8")?.to_owned()),
    }
}
