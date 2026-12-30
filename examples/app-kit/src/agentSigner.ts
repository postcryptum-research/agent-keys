/**
 * The `agent-signer` CLI, as this adapter drives it: `op send --json` for a
 * call judged by the mandate's allow-list, `order call` for a call at a
 * venue of rules. The CLI owns everything that touches the key; this
 * process sees only its result. Built after examples/agentkit/src/agentSigner.ts.
 */
import { spawn } from "node:child_process";

export interface AgentSignerOptions {
  /** Path to the `agent-signer` binary (built with the backend features you need). */
  bin: string;
  /** The agent config of the chain the call goes to. */
  agentConfig: string;
  /** Optional .env the CLI reads (RPC URL, bundler or gas wallet). */
  envFile?: string;
  /** Give up on a single operation after this long (hardware + inclusion). */
  timeoutMs?: number;
}

/** What the CLI prints for an included operation. */
export interface Included {
  tx: `0x${string}`;
  nonce: string;
  userOpHash: `0x${string}`;
}

/** Kernel's `PolicyFailed(uint256)`: the mandate refused the operation in validation. */
const POLICY_FAILED = "3e4983f6";
/** `CallRulesDecoder.WordRefused(uint256)`: an argument word does not pass its rule. */
const WORD_REFUSED = /d5de8278([0-9a-f]{64})/i;
/** `depositForBurn`'s seven words, as CCTP's recipe holds them. */
const DEPOSIT_FOR_BURN_WORDS = [
  "the amount",
  "the destination domain",
  "the mint recipient",
  "the burn token",
  "the destination caller",
  "the most fee",
  "the finality threshold",
];

/**
 * Lines the CLI prints on its way to the chain (`signer/crates/agent-signer/src/chain.rs`,
 * `send_raw_at`): the user operation's hash once the key has signed it, just before it
 * goes to a bundler, then `delivery: bundler accepted, waiting for inclusion`, or
 * `delivery: self-bundled via handleOps` just before `handleOps` is sent.
 */
const SIGNED = /^userOpHash:\s+(0x[0-9a-fA-F]{64})\s*$/gm;
const SELF_BUNDLED = /^delivery:\s+self-bundled via handleOps/m;
/** The EntryPoint's simulation refused `handleOps` (AA1x, AA2x, AA3x): nothing was sent. */
const ENTRY_POINT_REJECTED = /EntryPoint rejected the operation: AA\d\d/;
/** A bundler that answered the estimate with an error: the key had signed nothing yet. */
const refusedAtEstimate = (stderr: string) => stderr.includes("eth_estimateUserOperationGas") && stderr.includes("server returned an error response");
/**
 * The CLI's own refusals before the key signs, as `order call` and the send path word
 * them (`order.rs` `order_call` and `venue`, `chain.rs` `send_raw_at`).
 */
const REFUSED_BEFORE_SIGNING = [
  /refuse this call: its function is not listed/,
  /is not a venue decoder of this config/,
  /is not a venue of rules/,
  /less than this call is charged/,
  /nothing is signed/,
  /is not in this path's nonce space/,
];

/**
 * Whether a failed run of the CLI leaves nothing on its way to the chain: refused by the
 * mandate in validation, by the venue's rules, by a bundler at the estimate, or by the
 * CLI's own checks, all before the key signs. Anything else is an unknown outcome. Once
 * signed, only the EntryPoint's simulation of a `handleOps` the CLI was about to send
 * itself settles it. A bundler that was given the signed operation settles nothing by
 * its answer, an error among them: it holds the operation and can still deliver it while
 * the nonce is unused, which is what the CLI says of that case and why it names the
 * nonce a retry passes (#596). A retry (`retried`) is never settled by its own refusal:
 * the attempt it repeats may be the one that was included.
 */
export function refusedForGood(stderr: string, retried: boolean): boolean {
  if (retried) return false;
  if (SELF_BUNDLED.test(stderr)) return ENTRY_POINT_REJECTED.test(stderr);
  if (stderr.match(SIGNED)) return false;
  return (
    stderr.includes(POLICY_FAILED) ||
    WORD_REFUSED.test(stderr) ||
    refusedAtEstimate(stderr) ||
    REFUSED_BEFORE_SIGNING.some((r) => r.test(stderr))
  );
}

/** What an unknown outcome says, and how to find out. */
function mayBeIncluded(why: string, stderr: string, nonce: string | undefined): string {
  const hash = [...stderr.matchAll(SIGNED)].pop()?.[1];
  const which = [hash && `user operation ${hash}`, nonce && `EntryPoint nonce ${nonce}`].filter(Boolean).join(", ");
  return (
    `${why}. The operation may still be included${which ? ` (${which})` : ""}: read whether it was before anything new is tried, ` +
    "with `agent-signer permission review --agent <config>`, which lists the agent's operations since the mandate's install, " +
    "or the bundler's eth_getUserOperationReceipt for the hash. A retry through this adapter reuses the nonce, so it is made once at most"
  );
}

/** The operation was not made, or its outcome is not known. */
export class AgentSignerError extends Error {
  constructor(
    readonly reason: string,
    readonly stderr: string,
    /** The EntryPoint nonce the CLI chose before it sent, if it got that far. */
    readonly nonce: string | undefined,
    /**
     * True only when nothing is on its way: a refusal by the mandate, the venue's
     * rules, a bundler at the estimate, or the CLI before signing
     * ({@link refusedForGood}). False when the operation may be included, and when
     * the CLI never ran.
     */
    readonly definite: boolean,
  ) {
    super(reason);
    this.name = "AgentSignerError";
  }
}

/** One call through the allow-list: `op send --json`. */
export function sendCall(
  opts: AgentSignerOptions,
  call: { to: string; value?: bigint; data?: string },
  nonce?: string,
  signal?: AbortSignal,
): Promise<Included> {
  const args = ["op", "send", "--agent", opts.agentConfig, "--target", call.to, "--wei", (call.value ?? 0n).toString(), "--data", call.data ?? "0x", "--json"];
  return run(opts, args, nonce, signal);
}

/** One call at a venue of rules: `order call`, the registration and the call in one operation. */
export function orderCall(opts: AgentSignerOptions, decoder: string, data: string, nonce?: string, signal?: AbortSignal): Promise<Included> {
  return run(opts, ["order", "call", "--agent", opts.agentConfig, "--venue", decoder, "--data", data], nonce, signal);
}

function run(opts: AgentSignerOptions, args: string[], nonce: string | undefined, signal: AbortSignal | undefined): Promise<Included> {
  if (nonce !== undefined) args.push("--nonce", nonce);
  if (opts.envFile) args.push("--env-file", opts.envFile);
  return new Promise((resolve, reject) => {
    // checked before the CLI starts, never after: a started operation is not recalled
    if (signal?.aborted) {
      reject(new AgentSignerError("cancelled before the CLI was started", "", undefined, false));
      return;
    }
    const child = spawn(opts.bin, args, { stdio: ["ignore", "pipe", "pipe"] });
    let stdout = "";
    let stderr = "";
    child.stdout.on("data", (b) => (stdout += b));
    child.stderr.on("data", (b) => (stderr += b));
    const chosen = () => stderr.match(/^nonce:\s+(0x[0-9a-f]+)\s*$/m)?.[1];

    const timer = setTimeout(() => child.kill("SIGTERM"), opts.timeoutMs ?? 180_000);
    child.on("error", (e) => {
      clearTimeout(timer);
      reject(new AgentSignerError(`cannot run ${opts.bin}: ${e.message}`, "", undefined, false));
    });
    child.on("close", (code) => {
      clearTimeout(timer);
      if (code === null) {
        reject(new AgentSignerError(mayBeIncluded("agent-signer was stopped before it answered", stderr, chosen()), stderr, chosen(), false));
        return;
      }
      if (code !== 0) {
        const definite = refusedForGood(stderr, nonce !== undefined);
        reject(new AgentSignerError(definite ? explain(stderr) : mayBeIncluded(explain(stderr), stderr, chosen()), stderr, chosen(), definite));
        return;
      }
      try {
        const out = JSON.parse(stdout.trim().split("\n").pop()!) as Included;
        if (!/^0x[0-9a-fA-F]{64}$/.test(out.tx)) throw new Error("no transaction hash");
        resolve(out);
      } catch {
        // the CLI exits with 0 only once the operation is included
        reject(new AgentSignerError(mayBeIncluded(`unexpected agent-signer output: ${stdout}`, stderr, chosen()), stderr, chosen(), false));
      }
    });
  });
}

/** One readable line from the CLI's `Error: … Caused by: …` report. */
export function explain(stderr: string): string {
  if (stderr.includes(POLICY_FAILED)) {
    return "refused by the account's on-chain mandate (AgentPolicy) in validation: the target, selector, value, budget or a venue's rule does not allow it";
  }
  const word = stderr.match(WORD_REFUSED);
  if (word) {
    const n = Number(BigInt(`0x${word[1]}`));
    const name = DEPOSIT_FOR_BURN_WORDS[n];
    return `refused by the venue's rules before signing: argument word ${n}${name ? ` (for depositForBurn, ${name})` : ""} does not pass the owner's rule for it`;
  }
  const at = stderr.lastIndexOf("Error: ");
  const report = (at >= 0 ? stderr.slice(at + 7) : stderr).split("\n").filter((l) => !l.startsWith("ERROR:tcti"));
  return report.map((l) => l.trim()).filter(Boolean).join(" ").replace(/\s*Caused by:\s*/g, ": ") || "agent-signer failed";
}
