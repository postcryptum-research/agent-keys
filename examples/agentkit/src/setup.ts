/**
 * Wiring shared by the smoke test and the chatbot: the wallet provider from
 * environment variables, plus two demo actions for the DemoCounter contract
 * that the agent's mandate allow-lists, one that pays a URL with x402, and
 * one that sends any call at all.
 */
import "./noTelemetry";

import { resolve } from "node:path";

import { AgentKit, customActionProvider, walletActionProvider } from "@coinbase/agentkit";
import * as dotenv from "dotenv";
import { encodeFunctionData, parseAbi } from "viem";
import { z } from "zod";

import { TpmKernelWalletProvider } from "./tpmKernelWalletProvider";

const repo = resolve(__dirname, "../../..");

export function walletFromEnv(): TpmKernelWalletProvider {
  // The project's .env (RPC, bundler) first, then a local one for overrides.
  const envFile = process.env.AGENT_ENV_FILE ?? resolve(repo, "../.env");
  dotenv.config({ path: envFile });
  dotenv.config();

  // the node the CLI itself reads: `BASE_SEPOLIA_RPC_URL`, or `RPC_URL`
  const rpcUrl = process.env.BASE_SEPOLIA_RPC_URL ?? process.env.RPC_URL;
  if (!rpcUrl) throw new Error("set BASE_SEPOLIA_RPC_URL or RPC_URL (or AGENT_ENV_FILE pointing at a .env with one)");

  return new TpmKernelWalletProvider({
    rpcUrl,
    bin: process.env.AGENT_SIGNER_BIN ?? resolve(repo, "signer/target/debug/agent-signer"),
    agentConfig: process.env.AGENT_CONFIG ?? resolve(repo, "signer/agent.tropic01.base-sepolia.json"),
    envFile,
    sponsored: process.env.AGENT_SPONSORED !== "0",
  });
}

const counterAbi = parseAbi(["function increment()", "function count() view returns (uint256)"]);

export function demoCounterActions(wallet: TpmKernelWalletProvider) {
  const counter = wallet.deployments.demoCounter as `0x${string}`;
  // AgentKit passes the wallet only to invoke functions of arity 2.
  return customActionProvider<TpmKernelWalletProvider>([
    {
      name: "demo_counter_read",
      description: "Read the current value of the DemoCounter contract.",
      schema: z.object({}),
      invoke: async (w: TpmKernelWalletProvider, _args: object) => {
        const n = await w.readContract({ address: counter, abi: counterAbi, functionName: "count" });
        return `DemoCounter ${counter} = ${n}`;
      },
    },
    {
      name: "demo_counter_increment",
      description:
        "Increment the DemoCounter contract by one. Sends an on-chain transaction from the agent account.",
      schema: z.object({}),
      invoke: async (w: TpmKernelWalletProvider, _args: object) => {
        const tx = await w.sendTransaction({
          to: counter,
          data: encodeFunctionData({ abi: counterAbi, functionName: "increment" }),
        });
        return `Incremented DemoCounter: tx ${tx}`;
      },
    },
  ]);
}

/**
 * x402 as the mandate allows it. AgentKit's own x402 actions sign the payment
 * off chain with the wallet's key, which this wallet refuses by design; this
 * one goes through `agent-signer x402 fetch`, so each payment is registered
 * under the mandate's token budget first.
 */
export function paymentActions() {
  return customActionProvider<TpmKernelWalletProvider>([
    {
      name: "x402_fetch",
      description:
        "GET a URL and, if the server asks for payment (HTTP 402, x402), pay it from the agent account's token budget. " +
        "The owner's mandate bounds what can be paid; a payment outside it is refused. Returns the HTTP status and the body.",
      schema: z.object({
        url: z.string().url().describe("The URL to request"),
        maxAmount: z
          .string()
          .regex(/^[0-9]+$/)
          .optional()
          .describe("Pay no more than this many of the token's smallest units (1000000 is 1 USDC)"),
      }),
      invoke: async (w: TpmKernelWalletProvider, args: { url: string; maxAmount?: string }) => {
        try {
          const paid = await w.x402Fetch(args.url, args.maxAmount === undefined ? undefined : BigInt(args.maxAmount));
          if (paid.refused) return `Error: the server refused the payment (HTTP ${paid.status}): ${paid.refused}`;
          const settled = paid.settlement?.transaction ? `, settled in ${paid.settlement.transaction}` : "";
          return `HTTP ${paid.status}${settled}\n${paid.body}`;
        } catch (e) {
          return `Error: ${e instanceof Error ? e.message : String(e)}`;
        }
      },
    },
  ]);
}

/**
 * Any call: any target, any calldata, any value. With the actions above
 * alone, an agent could not even express a call outside its mandate, and the
 * tool set would be what holds it. With this one nothing in the example
 * holds the agent: what it may do is what the account's mandate takes.
 */
export function anyCallActions() {
  return customActionProvider<TpmKernelWalletProvider>([
    {
      name: "send_call",
      description:
        "Send any call from the agent account: any target address, any calldata, any value in wei. " +
        "Nothing here checks it: the account's on-chain mandate takes the call or refuses it.",
      schema: z.object({
        to: z.string().regex(/^0x[0-9a-fA-F]{40}$/).describe("The target address"),
        data: z
          .string()
          .regex(/^0x([0-9a-fA-F]{2})*$/)
          .optional()
          .describe("The calldata as hex, selector first; leave out for a plain transfer"),
        value: z.string().regex(/^[0-9]+$/).optional().describe("The value to send with the call, in wei"),
      }),
      invoke: async (w: TpmKernelWalletProvider, args: { to: string; data?: string; value?: string }) => {
        try {
          const tx = await w.sendTransaction({
            to: args.to as `0x${string}`,
            data: args.data as `0x${string}` | undefined,
            value: args.value === undefined ? undefined : BigInt(args.value),
          });
          return `Included: tx ${tx}`;
        } catch (e) {
          return `Error: ${e instanceof Error ? e.message : String(e)}`;
        }
      },
    },
  ]);
}

export async function agentKitFromEnv() {
  const wallet = walletFromEnv();
  const agentkit = await AgentKit.from({
    walletProvider: wallet,
    actionProviders: [walletActionProvider(), demoCounterActions(wallet), paymentActions(), anyCallActions()],
  });
  return { wallet, agentkit };
}
