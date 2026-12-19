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

/** The operation was not made, or its outcome is not known. */
export class AgentSignerError extends Error {
  constructor(
    readonly reason: string,
    readonly stderr: string,
    /** The EntryPoint nonce the CLI chose before it sent, if it got that far. */
    readonly nonce: string | undefined,
    /** True when the CLI ended with its own answer; false when it was stopped or never ran. */
    readonly answered: boolean,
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
        reject(new AgentSignerError("agent-signer was stopped before it answered: the operation may or may not be included", stderr, chosen(), false));
        return;
      }
      if (code !== 0) {
        reject(new AgentSignerError(explain(stderr), stderr, chosen(), true));
        return;
      }
      try {
        const out = JSON.parse(stdout.trim().split("\n").pop()!) as Included;
        if (!/^0x[0-9a-fA-F]{64}$/.test(out.tx)) throw new Error("no transaction hash");
        resolve(out);
      } catch {
        reject(new AgentSignerError(`unexpected agent-signer output: ${stdout}`, stderr, chosen(), true));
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
