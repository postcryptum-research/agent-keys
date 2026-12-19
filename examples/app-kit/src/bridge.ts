/**
 * The demonstration: App Kit bridges USDC from Base Sepolia into Arc testnet
 * through an agent-keys account. The burn is the agent's operation under
 * the bridge mandate on Base Sepolia (`order call`); the mint is the agent's
 * operation under a mandate on Arc testnet that allows `receiveMessage` at
 * CCTP's transmitter (`op send`). Every path and URL comes from the
 * environment; see README.md.
 *
 *   npm run bridge                        # 1 USDC to the account's own address on Arc testnet
 *   npm run bridge -- --amount 0.5
 *   npm run bridge -- --recipient <address>   # another recipient: the mandate refuses it before signing
 */
import { parseArgs } from "node:util";
import { AppKit } from "@circle-fin/app-kit";
import { ArcTestnet, BaseSepolia } from "@circle-fin/app-kit/chains";
import { isSigningRejected } from "@circle-fin/adapter-viem-v2/next";
import { createAgentKeysAdapter, direct } from "./adapter.js";

const need = (name: string): string => {
  const v = process.env[name];
  if (!v) throw new Error(`set ${name} (see README.md)`);
  return v;
};

const { values } = parseArgs({ options: { amount: { type: "string", default: "1.00" }, recipient: { type: "string" } } });

const adapter = createAgentKeysAdapter({
  bin: need("AGENT_SIGNER_BIN"),
  chains: [
    { chain: direct(BaseSepolia), agentConfig: need("BASE_SEPOLIA_AGENT"), envFile: process.env.BASE_SEPOLIA_ENV, rpcUrl: need("BASE_SEPOLIA_RPC") },
    { chain: direct(ArcTestnet), agentConfig: need("ARC_TESTNET_AGENT"), envFile: process.env.ARC_TESTNET_ENV, rpcUrl: need("ARC_TESTNET_RPC") },
  ],
});

// the kit's telemetry off: it would send the chains, the amount and the burn's hash to Circle
const kit = new AppKit({ disableAnalytics: true, disableErrorReporting: true });

const result = await kit.bridge({
  from: { adapter, chain: direct(BaseSepolia) },
  to: { adapter, chain: direct(ArcTestnet), ...(values.recipient ? { recipientAddress: values.recipient } : {}) },
  amount: values.amount!,
  config: { transferSpeed: "SLOW" },
});

// a decline carries the CLI's reason in its trace; any other error says itself whether the operation may be included
const reason = (e: unknown) => (e as { cause?: { trace?: { reason?: string } } }).cause?.trace?.reason;
for (const s of result.steps) {
  const why = s.error ? ` (${isSigningRejected(s.error) ? `declined by the signer: ${reason(s.error)}` : (s.errorMessage ?? String(s.error))})` : "";
  console.log(`${s.name.padEnd(18)} ${s.state.padEnd(8)} ${s.txHash ?? ""}${why}`);
}
console.log(`state: ${result.state}`);
process.exitCode = result.state === "success" ? 0 : 1;
