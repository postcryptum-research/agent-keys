/**
 * An adapter that lets Circle's App Kit drive an agent-keys account.
 *
 * The kit builds each step's calls and hands them to a signing strategy
 * (`externalSigning` of `@circle-fin/adapter-viem-v2/next`); this strategy
 * passes them to the `agent-signer` CLI, which signs them in hardware as one
 * ERC-4337 operation under the owner's mandate and returns the hash of the
 * transaction that carried it. The kit then reads that receipt as for any
 * other wallet. The mandate decides; the adapter only routes:
 *
 * - a call at a venue of rules of the chain's agent config (for CCTP, the
 *   messenger) goes to `agent-signer order call`;
 * - any other call goes to `agent-signer op send --json`, judged by the
 *   mandate's allow-list;
 * - the kit's approval before such a call is dropped when it is exactly the
 *   approval of that venue's spender: the owner gave the venue its
 *   allowance with the mandate, and the agent approves nothing.
 */
import { readFileSync } from "node:fs";
import { createPublicClient, http, keccak256, parseAbi, stringToHex, type PublicClient } from "viem";
import {
  createSigningRejectedError,
  createViemAdapter,
  externalSigning,
  type EVMChainDefinition,
  type EvmCallsPayload,
  type SigningContext,
} from "@circle-fin/adapter-viem-v2/next";
import { AgentSignerError, orderCall, sendCall, type AgentSignerOptions, type Included } from "./agentSigner.js";

export interface AgentKeysChain {
  /** The kit's chain definition, passed through `direct()` where the account bridges from. */
  chain: EVMChainDefinition;
  /** The agent config for this chain; it pins `account`, the same on every chain. */
  agentConfig: string;
  /** The .env the CLI reads for this chain (its RPC URL, a bundler or the gas wallet). */
  envFile?: string;
  /** The RPC the kit reads this chain through (balances, receipts, the venue's decoder). */
  rpcUrl: string;
}

export interface AgentKeysOptions {
  /** Path to the `agent-signer` binary. */
  bin: string;
  chains: AgentKeysChain[];
  /** Give up on one operation after this long; the default is the CLI wrapper's. */
  timeoutMs?: number;
}

/** A venue of rules as the chain has it: its decoder, its contract and its spender. */
interface Venue {
  decoder: `0x${string}`;
  place: string;
  spender: string;
}

const NAME = "agent-keys";
/** `approve(address,uint256)` and `increaseAllowance(address,uint256)`. */
const APPROVALS = ["0x095ea7b3", "0x39509351"];
/** `depositForBurn(uint256,uint32,bytes32,address,bytes32,uint256,uint32)`, CCTP V2's burn. */
const DEPOSIT_FOR_BURN = "0x8e0250ee";
const DECODER = parseAbi(["function venue() view returns (address)", "function spender() view returns (address)"]);

const same = (a: string | null | undefined, b: string | null | undefined) => !!a && !!b && a.toLowerCase() === b.toLowerCase();

/**
 * The kit's chain definition without its own bridge contract. The kit then
 * burns with `depositForBurn` at CCTP's messenger, the call a mandate's
 * recipe for CCTP allows, instead of through Circle's bridge contract, which
 * is no venue of the mandate. This is how the kit's code treats a chain
 * given as an object (read in the pinned versions), not a documented promise.
 */
export function direct<C extends EVMChainDefinition>(chain: C): C {
  const { bridge: _, ...rest } = chain.kitContracts ?? {};
  return { ...chain, kitContracts: rest };
}

/** The kit's adapter for the account: one agent config per chain, one account on all. */
export function createAgentKeysAdapter(o: AgentKeysOptions) {
  const account = accountOf(o.chains);
  const rpc = new Map(o.chains.map((c) => [c.chain.chainId, c.rpcUrl]));
  return createViemAdapter({
    capabilities: { addressContext: "user-controlled", supportedChains: o.chains.map((c) => c.chain) },
    getPublicClient: ({ chain }) => {
      const url = rpc.get(chain.id);
      if (!url) throw new Error(`no agent config for chain ${chain.id}`);
      return createPublicClient({ chain, transport: http(url) }) as PublicClient;
    },
    signing: agentKeysSigning(o, account),
    address: account,
  });
}

/**
 * The signing strategy: `broadcasts` because the CLI submits the operation,
 * `atomicBatch` because one operation holds several calls, so the kit's
 * approval arrives with the call it is for. No typed data: the kit refuses
 * it at dispatch, before anything reaches the CLI.
 */
export function agentKeysSigning(o: AgentKeysOptions, account: `0x${string}`) {
  const byChain = new Map(o.chains.map((c) => [c.chain.chainId, c]));
  const venues = new Map<number, Promise<Venue[]>>();
  // The nonce each payload's last unfinished attempt was given: a retry of
  // the same payload reuses it, so it is included once at most.
  const pending = new Map<string, string>();

  return externalSigning({
    broadcasts: true,
    atomicBatch: true,
    sign: async (p: EvmCallsPayload, ctx: SigningContext) => {
      const refuse = (reason: string, trace: Record<string, unknown> = {}) => createSigningRejectedError(NAME, ctx.intent, { reason, ...trace });
      const c = byChain.get(p.chain.chainId);
      if (!c) throw refuse(`no agent config for chain ${p.chain.chainId}`);
      if (!same(p.fromAddress, account)) throw refuse(`the sender ${p.fromAddress} is not the account ${account}`);
      const kitBridge = p.chain.kitContracts?.bridge;
      for (const call of p.calls) {
        if (same(call.to, kitBridge) || (isApproval(call) && same(spenderOf(call), kitBridge))) {
          throw refuse(`a call to the kit's own bridge contract ${kitBridge}, which is no venue of the mandate: pass the chain as direct(chain)`);
        }
      }
      let read = venues.get(c.chain.chainId);
      if (!read) {
        read = readVenues(c);
        venues.set(c.chain.chainId, read);
        read.catch(() => venues.delete(c.chain.chainId)); // read again next time
      }
      const known = await read;
      const at = (to: string) => known.find((v) => same(v.place, to));

      let calls = [...p.calls];
      if (calls.length === 2 && isApproval(calls[0])) {
        const v = at(calls[1].to);
        // dropped only when it is exactly the approval of the venue's spender in the chain's USDC: dropping it gives nothing
        if (!v || !same(calls[0].to, p.chain.usdcAddress) || !same(spenderOf(calls[0]), v.spender) || (calls[0].value ?? 0n) !== 0n) {
          throw refuse("an approval the mandate does not give: the agent approves nothing; the owner gives a venue's spender its allowance with the mandate");
        }
        calls = [calls[1]];
      }
      if (calls.length !== 1) throw refuse(`a batch of ${calls.length} calls, which this adapter does not send`);
      const [call] = calls;
      if (isApproval(call)) {
        throw refuse("a lone approval: leave the kit's batching on, so the approval comes with the call it is for; the owner's allowance to the venue serves that call");
      }
      // The deployed recipe for CCTP holds standard finality and no fee. A
      // fast transfer would be refused by the venue's rules too; said here in
      // the kit's own terms. A second recipe for fast transfers is the owner's
      // decision, and this check goes with it.
      const finality = burnFinality(call.data);
      if (finality !== undefined && finality !== 2000n) {
        throw refuse(`a fast transfer (finality threshold ${finality}): the mandate's recipe for CCTP takes standard finality and no fee; bridge with config: { transferSpeed: 'SLOW' }`);
      }

      const opts: AgentSignerOptions = { bin: o.bin, agentConfig: c.agentConfig, envFile: c.envFile, timeoutMs: o.timeoutMs };
      const key = `${c.chain.chainId}:${keccak256(stringToHex(JSON.stringify([call.to.toLowerCase(), call.data ?? "0x", (call.value ?? 0n).toString()])))}`;
      const v = at(call.to);
      let done: Included;
      try {
        if (v) {
          if ((call.value ?? 0n) !== 0n) throw refuse("native value with a call at a venue of rules, which takes none");
          done = await orderCall(opts, v.decoder, call.data ?? "0x", pending.get(key), ctx.signal);
        } else {
          done = await sendCall(opts, call, pending.get(key), ctx.signal);
        }
      } catch (e) {
        if (!(e instanceof AgentSignerError)) throw e;
        if (!e.definite) {
          // the operation may be on its way: not a refusal, which would invite a new attempt
          // with a new nonce; a retry of the same calls here reuses this one
          if (e.nonce !== undefined) pending.set(key, e.nonce);
          throw e;
        }
        throw refuse(e.reason, { stderr: e.stderr, nonce: e.nonce });
      }
      pending.delete(key);
      return { txHash: done.tx };
    },
  });
}

function isApproval(call: { data?: string }): boolean {
  const d = call.data ?? "0x";
  return d.length === 2 + 8 + 128 && APPROVALS.includes(d.slice(0, 10).toLowerCase());
}

function spenderOf(call: { data?: string }): string {
  return `0x${(call.data ?? "").slice(10 + 24, 10 + 64)}`;
}

/** `depositForBurn`'s seventh word, the finality threshold: 2000 standard, 1000 fast. */
function burnFinality(data: string | undefined): bigint | undefined {
  const d = data ?? "0x";
  if (d.slice(0, 10).toLowerCase() !== DEPOSIT_FOR_BURN || d.length !== 2 + 8 + 7 * 64) return undefined;
  return BigInt(`0x${d.slice(10 + 6 * 64)}`);
}

function readConfig(path: string): { account?: string; policy?: { venues?: { kind: string; decoder: string }[] } } {
  return JSON.parse(readFileSync(path, "utf8"));
}

/** The one account every chain's config pins. */
function accountOf(chains: AgentKeysChain[]): `0x${string}` {
  if (chains.length === 0) throw new Error("no chains");
  const pinned = chains.map((c) => readConfig(c.agentConfig).account);
  const first = pinned[0];
  if (!first || !/^0x[0-9a-fA-F]{40}$/.test(first)) throw new Error(`${chains[0].agentConfig} pins no "account"`);
  pinned.forEach((a, i) => {
    if (!same(a, first)) throw new Error(`${chains[i].agentConfig} pins another account (${a ?? "none"}) than ${first}: one adapter is one account`);
  });
  return first as `0x${string}`;
}

/** The config's venues of rules, each with the contract and the spender its decoder names on chain. */
async function readVenues(c: AgentKeysChain): Promise<Venue[]> {
  const pc = createPublicClient({ transport: http(c.rpcUrl) });
  const rules = (readConfig(c.agentConfig).policy?.venues ?? []).filter((v) => v.kind === "rules");
  return Promise.all(
    rules.map(async (v) => {
      const decoder = v.decoder as `0x${string}`;
      const [place, spender] = await Promise.all([
        pc.readContract({ address: decoder, abi: DECODER, functionName: "venue" }),
        pc.readContract({ address: decoder, abi: DECODER, functionName: "spender" }),
      ]);
      return { decoder, place, spender };
    }),
  );
}
