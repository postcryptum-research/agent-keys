/**
 * The adapter against the pinned App Kit, with no chain and no network: a
 * stand-in for `agent-signer` records the arguments it is started with and
 * answers as told; a stand-in RPC answers the kit's reads; Circle's
 * attestation API is answered in-process, and any other request out of the
 * process fails the test. What the mandate itself refuses is tested where
 * the mandate is (`signer/crates/agent-signer/tests/anvil_cli.rs`, the
 * contracts' tests); here, how the kit's calls reach the CLI and how the
 * CLI's answers reach the kit.
 */
import { after, before, beforeEach, describe, it } from "node:test";
import assert from "node:assert/strict";
import { chmodSync, mkdtempSync, readFileSync, rmSync, writeFileSync, existsSync } from "node:fs";
import { createServer, type Server } from "node:http";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { decodeFunctionData, encodeFunctionData, pad, parseAbi, toFunctionSelector, type Hex } from "viem";
import { AppKit } from "@circle-fin/app-kit";
import { ArcTestnet, BaseSepolia, EthereumSepolia } from "@circle-fin/app-kit/chains";
import { isSigningRejected } from "@circle-fin/adapter-viem-v2/next";
import { agentKeysSigning, createAgentKeysAdapter, direct } from "../src/adapter.js";
import { refusedForGood } from "../src/agentSigner.js";

const ACCOUNT = "0x000000000000000000000000000000000000acc1";
const OUTSIDER = "0x000000000000000000000000000000000000dead";
const DECODER = "0xc5135ac6a911b692173f2626dd57ff1d80d16f62";
const MESSENGER = "0x8fe6b999dc680ccfdd5bf7eb0974218be2542daa";
const TRANSMITTER = "0xe737e5cebeeba77efe34d4aa090756590b1ce275";
const KIT_BRIDGE = "0xc5567a5e3370d4dbfb0540025078e283e36a363d";
const BURN_TX = `0x${"b1".repeat(32)}` as Hex;
const MINT_TX = `0x${"a7".repeat(32)}` as Hex;
const USER_OP = `0x${"0e".repeat(32)}`;

const CCTP = parseAbi([
  "function depositForBurn(uint256 amount, uint32 destinationDomain, bytes32 mintRecipient, address burnToken, bytes32 destinationCaller, uint256 maxFee, uint32 minFinalityThreshold)",
  "function receiveMessage(bytes message, bytes attestation)",
]);
const ERC20 = parseAbi(["function approve(address,uint256)", "function increaseAllowance(address,uint256)"]);

const dir = mkdtempSync(join(tmpdir(), "app-kit-adapter-"));
const bin = join(dir, "agent-signer");
const baseCfg = join(dir, "base.json");
const arcCfg = join(dir, "arc.json");

/** One answer of the stand-in CLI: its exit code, its output, and how long it hangs first. */
interface Answer {
  code?: number;
  stdout?: string;
  stderr?: string;
  hangMs?: number;
}
const answer = (...a: Answer[]) => writeFileSync(join(dir, "plan.json"), JSON.stringify(a));
const started = (): string[][] =>
  existsSync(join(dir, "calls.jsonl")) ? readFileSync(join(dir, "calls.jsonl"), "utf8").trim().split("\n").filter(Boolean).map((l) => JSON.parse(l)) : [];
const included = (tx: Hex, nonce = "0x1") => ({ stderr: `nonce:          ${nonce}\n`, stdout: JSON.stringify({ tx, nonce, userOpHash: `0x${"0".repeat(64)}` }) });

let rpc: Server;
let rpcUrl = "";
const reached: string[] = [];
const realFetch = globalThis.fetch;

before(async () => {
  // node reads `--env-file` wherever it stands unless `--` comes first, so the stand-in is a shell script
  writeFileSync(bin, `#!/bin/sh\nexec node "${join(dir, "stub.cjs")}" -- "$@"\n`);
  writeFileSync(
    join(dir, "stub.cjs"),
    `const fs = require("node:fs"), path = require("node:path");
const dir = ${JSON.stringify(dir)};
fs.appendFileSync(path.join(dir, "calls.jsonl"), JSON.stringify(process.argv.slice(3)) + "\\n");
const plan = JSON.parse(fs.readFileSync(path.join(dir, "plan.json"), "utf8"));
const a = plan.shift() || { code: 99, stderr: "Error: the test gave no answer" };
fs.writeFileSync(path.join(dir, "plan.json"), JSON.stringify(plan));
process.stderr.write(a.stderr || "");
setTimeout(() => { process.stdout.write(a.stdout || ""); process.exit(a.code || 0); }, a.hangMs || 0);
`,
  );
  chmodSync(bin, 0o755);
  writeFileSync(baseCfg, JSON.stringify({ account: ACCOUNT, policy: { venues: [{ kind: "rules", decoder: DECODER }] } }));
  writeFileSync(arcCfg, JSON.stringify({ account: ACCOUNT, policy: {} }));

  rpc = createServer((req, res) => {
    let body = "";
    req.on("data", (b) => (body += b));
    req.on("end", () => {
      const chainId = Number(req.url!.slice(1));
      const one = (r: { id: number; method: string; params: any[] }) => ({ jsonrpc: "2.0", id: r.id, ...answerRpc(chainId, r.method, r.params) });
      const parsed = JSON.parse(body);
      res.setHeader("content-type", "application/json");
      res.end(JSON.stringify(Array.isArray(parsed) ? parsed.map(one) : one(parsed)));
    });
  });
  await new Promise<void>((r) => rpc.listen(0, "127.0.0.1", r));
  const { port } = rpc.address() as { port: number };
  rpcUrl = `http://127.0.0.1:${port}`;

  globalThis.fetch = async (input: Parameters<typeof fetch>[0], init?: RequestInit) => {
    const url = typeof input === "string" ? input : input instanceof URL ? input.href : input.url;
    if (url.startsWith(rpcUrl)) return realFetch(input, init);
    reached.push(url);
    const m = url.match(/^https:\/\/iris-api-sandbox\.circle\.com\/v2\/messages\/6\?transactionHash=(0x[0-9a-f]{64})$/);
    if (m) return Response.json(attestation(m[1]));
    // the fee tiers the kit asks for before a fast transfer
    if (url === "https://iris-api-sandbox.circle.com/v2/burn/USDC/fees/6/26") return Response.json([{ finalityThreshold: 1000, minimumFee: 1 }, { finalityThreshold: 2000, minimumFee: 0 }]);
    throw new Error(`the test reaches no network: ${url}`);
  };
});

after(() => {
  globalThis.fetch = realFetch;
  rpc.close();
  rmSync(dir, { recursive: true, force: true });
});

beforeEach(() => {
  rmSync(join(dir, "calls.jsonl"), { force: true });
  reached.length = 0;
  recipient = ACCOUNT;
});

/** Whom the attested message names as recipient: the account, unless a test bridges to someone else. */
let recipient = ACCOUNT;

/** Circle's answer for the burn: what the kit checks before it mints. */
function attestation(tx: string) {
  return {
    messages: [
      {
        message: `0x${"11".repeat(40)}`,
        attestation: `0x${"22".repeat(65)}`,
        eventNonce: `0x${"33".repeat(32)}`,
        cctpVersion: 2,
        status: "complete",
        decodedMessage: {
          sourceDomain: "6",
          destinationDomain: "26",
          minFinalityThreshold: "2000",
          finalityThresholdExecuted: "2000",
          sender: MESSENGER,
          recipient: MESSENGER,
          decodedMessageBody: {
            burnToken: BaseSepolia.usdcAddress,
            mintRecipient: recipient,
            amount: "1000000",
            messageSender: ACCOUNT,
            maxFee: "0",
            feeExecuted: "0",
            expirationBlock: "0",
            hookData: null,
          },
        },
        txHash: tx,
      },
    ],
  };
}

const word = (hex: string) => pad(hex as Hex, { size: 32 });
const SELECTOR = {
  venue: toFunctionSelector("venue()"),
  spender: toFunctionSelector("spender()"),
  balanceOf: toFunctionSelector("balanceOf(address)"),
  allowance: toFunctionSelector("allowance(address,address)"),
  decimals: toFunctionSelector("decimals()"),
};

/** The stand-in RPC: the decoder names the messenger, the account holds USDC, every hash is included. */
function answerRpc(chainId: number, method: string, params: any[]): { result: unknown } | { error: { code: number; message: string } } {
  switch (method) {
    case "eth_chainId":
      return { result: `0x${chainId.toString(16)}` };
    case "eth_blockNumber":
      return { result: "0x100" };
    case "eth_gasPrice":
    case "eth_maxPriorityFeePerGas":
      return { result: "0x1" };
    case "eth_estimateGas":
      return { result: "0x30000" };
    case "eth_getCode":
      return { result: "0x" };
    case "eth_getBalance":
      return { result: "0xde0b6b3a7640000" };
    case "eth_getBlockByNumber":
      return { result: { number: "0x100", hash: `0x${"0".repeat(63)}1`, baseFeePerGas: "0x1", timestamp: "0x1", transactions: [] } };
    case "eth_call": {
      const { to, data } = params[0] as { to: string; data: string };
      const sel = data.slice(0, 10);
      if (to.toLowerCase() === DECODER && (sel === SELECTOR.venue || sel === SELECTOR.spender)) return { result: word(MESSENGER) };
      if (sel === SELECTOR.balanceOf) return { result: word("0xe8d4a51000") }; // 1,000,000 USDC
      if (sel === SELECTOR.decimals) return { result: word("0x6") };
      return { result: word("0x0") };
    }
    case "eth_getTransactionReceipt": {
      const hash = params[0] as string;
      return {
        result: {
          transactionHash: hash,
          transactionIndex: "0x0",
          blockHash: `0x${"0".repeat(63)}1`,
          blockNumber: "0x100",
          from: ACCOUNT,
          to: ACCOUNT,
          cumulativeGasUsed: "0x30000",
          gasUsed: "0x30000",
          effectiveGasPrice: "0x1",
          contractAddress: null,
          logs: [],
          logsBloom: `0x${"0".repeat(512)}`,
          status: "0x1",
          type: "0x2",
        },
      };
    }
    default:
      return { error: { code: -32601, message: `the stand-in RPC does not answer ${method}` } };
  }
}

const chains = () => [
  { chain: direct(BaseSepolia), agentConfig: baseCfg, envFile: join(dir, "base.env"), rpcUrl: `${rpcUrl}/84532` },
  { chain: direct(ArcTestnet), agentConfig: arcCfg, envFile: join(dir, "arc.env"), rpcUrl: `${rpcUrl}/5042002` },
];
const kit = () => new AppKit({ disableAnalytics: true, disableErrorReporting: true });
const ctx = { intent: { action: "execute", step: "batch" } };
const burn = (o: { recipient?: string; maxFee?: bigint; finality?: number } = {}) =>
  encodeFunctionData({
    abi: CCTP,
    functionName: "depositForBurn",
    args: [1_000_000n, 26, word(o.recipient ?? ACCOUNT), BaseSepolia.usdcAddress, word("0x0"), o.maxFee ?? 0n, o.finality ?? 2000],
  });
const approve = (spender: string, fn: "approve" | "increaseAllowance" = "increaseAllowance") =>
  encodeFunctionData({ abi: ERC20, functionName: fn, args: [spender as Hex, 1_000_000n] });
const payload = (calls: { to: string; data: Hex; value?: bigint }[], from = ACCOUNT) => ({
  type: "evm-calls" as const,
  chain: direct(BaseSepolia),
  calls: calls as { to: Hex; data: Hex; value?: bigint }[],
  fromAddress: from as Hex,
});

describe("a bridge through App Kit", () => {
  it("burns by `order call` with the kit's approval dropped, mints by `op send`, and reaches only Circle's attestation API", async () => {
    answer(included(BURN_TX), included(MINT_TX));
    const adapter = createAgentKeysAdapter({ bin, chains: chains() });
    const r = await kit().bridge({
      from: { adapter, chain: direct(BaseSepolia) },
      to: { adapter, chain: direct(ArcTestnet) },
      amount: "1.00",
      config: { transferSpeed: "SLOW" },
    });
    assert.equal(r.state, "success", JSON.stringify(r.steps.map((s) => [s.name, s.state, s.errorMessage])));
    const step = (name: string) => r.steps.find((s) => s.name.toLowerCase() === name)!;
    assert.equal(step("approve").txHash, BURN_TX); // one operation: the approval was part of the burn's batch
    assert.equal(step("burn").txHash, BURN_TX);
    assert.equal(step("mint").txHash, MINT_TX);

    const [burnArgs, mintArgs, more] = started();
    assert.equal(more, undefined);
    assert.deepEqual(burnArgs.slice(0, 7), ["order", "call", "--agent", baseCfg, "--venue", DECODER, "--data"]);
    assert.deepEqual(burnArgs.slice(8), ["--env-file", join(dir, "base.env")]);
    // the kit's burn under direct(): depositForBurn at the messenger, word for word the deployed recipe
    const { functionName, args } = decodeFunctionData({ abi: CCTP, data: burnArgs[7] as Hex });
    assert.equal(functionName, "depositForBurn");
    assert.deepEqual(args, [1_000_000n, 26, word(ACCOUNT), BaseSepolia.usdcAddress, word("0x0"), 0n, 2000]);

    assert.deepEqual(mintArgs.slice(0, 6), ["op", "send", "--agent", arcCfg, "--target", mintArgs[5]]);
    assert.equal(mintArgs[5].toLowerCase(), TRANSMITTER);
    assert.deepEqual(mintArgs.slice(6, 8), ["--wei", "0"]);
    const mint = decodeFunctionData({ abi: CCTP, data: mintArgs[9] as Hex });
    assert.equal(mint.functionName, "receiveMessage");
    assert.deepEqual(mintArgs.slice(10), ["--json", "--env-file", join(dir, "arc.env")]);

    // the telemetry is off and the fee API is not asked: beside Circle's public list of CCTPx
    // tokens, which the kit reads for its other provider (refused here, and CCTP V2 is asked
    // first), the burn's attestation is all it fetched
    assert.equal(mint.args[0], `0x${"11".repeat(40)}`);
    assert.deepEqual(
      reached.filter((u) => !/^https:\/\/iris-api(-sandbox)?\.circle\.com\/v2\/cctpx\/tokens$/.test(u)),
      [`https://iris-api-sandbox.circle.com/v2/messages/6?transactionHash=${BURN_TX}`],
    );
  });

  it("surfaces the mandate's refusal as the kit's 'signer declined' error, with the CLI's reason", async () => {
    recipient = OUTSIDER;
    // what agent-signer prints when the venue's decoder refuses the recipient's word
    answer({ code: 1, stderr: `Error: the call was not made\n\nCaused by:\n    server returned an error response: error code 3: execution reverted, data: "0xd5de8278${"0".repeat(63)}2"\n` });
    const adapter = createAgentKeysAdapter({ bin, chains: chains() });
    const r = await kit().bridge({
      from: { adapter, chain: direct(BaseSepolia) },
      to: { adapter, chain: direct(ArcTestnet), recipientAddress: OUTSIDER },
      amount: "1.00",
      config: { transferSpeed: "SLOW" },
    });
    assert.equal(r.state, "error");
    const failed = r.steps.find((s) => s.state === "error")!;
    assert.ok(isSigningRejected(failed.error), String(failed.error));
    const reason = (failed.error as { cause?: { trace?: { reason?: string } } }).cause?.trace?.reason ?? "";
    assert.match(reason, /argument word 2 \(for depositForBurn, the mint recipient\)/);
    // the CLI was asked once, for the burn to the outsider; nothing was minted
    const [burnArgs, more] = started();
    assert.equal(more, undefined);
    const { args } = decodeFunctionData({ abi: CCTP, data: burnArgs[7] as Hex });
    assert.equal(args[2], word(OUTSIDER));
  });

  it("fails the step without 'signer declined' when the burn may be on its way", async () => {
    answer({
      code: 1,
      stderr: `nonce:          0x9\nuserOpHash:     ${USER_OP}\ndelivery:       bundler accepted, waiting for inclusion\nError: the call was not made\n\nCaused by:\n    operation ${USER_OP} not included within 120s\n`,
    });
    const adapter = createAgentKeysAdapter({ bin, chains: chains() });
    const r = await kit().bridge({ from: { adapter, chain: direct(BaseSepolia) }, to: { adapter, chain: direct(ArcTestnet) }, amount: "1.00", config: { transferSpeed: "SLOW" } });
    assert.equal(r.state, "error");
    const failed = r.steps.find((s) => s.state === "error")!;
    assert.ok(!isSigningRejected(failed.error), String(failed.error));
    assert.ok((failed.errorMessage ?? "").includes(`may still be included (user operation ${USER_OP}, EntryPoint nonce 0x9)`), failed.errorMessage);
  });

  it("refuses the kit's default, a fast transfer, before the CLI is started", async () => {
    const adapter = createAgentKeysAdapter({ bin, chains: chains() });
    const r = await kit().bridge({ from: { adapter, chain: direct(BaseSepolia) }, to: { adapter, chain: direct(ArcTestnet) }, amount: "1.00" });
    assert.equal(r.state, "error");
    const failed = r.steps.find((s) => s.state === "error")!;
    assert.ok(isSigningRejected(failed.error), String(failed.error));
    assert.match(JSON.stringify((failed.error as { cause?: unknown }).cause), /a fast transfer \(finality threshold 1000\).*transferSpeed: 'SLOW'/);
    assert.deepEqual(started(), []);
  });

  it("refuses the kit's own bridge contract with the hint to pass direct(chain)", async () => {
    answer(included(BURN_TX));
    const adapter = createAgentKeysAdapter({ bin, chains: [{ ...chains()[0], chain: BaseSepolia }, chains()[1]] });
    const r = await kit().bridge({
      from: { adapter, chain: BaseSepolia },
      to: { adapter, chain: direct(ArcTestnet) },
      amount: "1.00",
      config: { transferSpeed: "SLOW" },
    });
    assert.equal(r.state, "error");
    const failed = r.steps.find((s) => s.state === "error")!;
    assert.ok(isSigningRejected(failed.error), String(failed.error));
    assert.match(JSON.stringify((failed.error as { cause?: unknown }).cause), new RegExp(`${KIT_BRIDGE}.*direct\\(chain\\)`, "i"));
    assert.deepEqual(started(), []);
  });
});

describe("the strategy", () => {
  const strategy = () => agentKeysSigning({ bin, chains: chains(), timeoutMs: 2_000 }, ACCOUNT);
  const refused = async (p: ReturnType<typeof payload>, why: RegExp) => {
    await assert.rejects(strategy().execute(p, ctx), (e: unknown) => {
      assert.ok(isSigningRejected(e), String(e));
      assert.match(JSON.stringify((e as { cause?: unknown }).cause), why);
      return true;
    });
    assert.deepEqual(started(), []);
  };

  it("drops the kit's approval only when it is exactly the venue spender's, in the chain's USDC", async () => {
    for (const fn of ["approve", "increaseAllowance"] as const) {
      rmSync(join(dir, "calls.jsonl"), { force: true });
      answer(included(BURN_TX));
      const r = await strategy().execute(payload([{ to: BaseSepolia.usdcAddress, data: approve(MESSENGER, fn) }, { to: MESSENGER, data: burn() }]), ctx);
      assert.deepEqual(r, { type: "broadcasted", txHash: BURN_TX, signerAddress: undefined });
      assert.deepEqual(started(), [["order", "call", "--agent", baseCfg, "--venue", DECODER, "--data", burn(), "--env-file", join(dir, "base.env")]]);
    }
    rmSync(join(dir, "calls.jsonl"), { force: true });
    const approval = /an approval the mandate does not give/;
    await refused(payload([{ to: BaseSepolia.usdcAddress, data: approve(OUTSIDER) }, { to: MESSENGER, data: burn() }]), approval);
    await refused(payload([{ to: ArcTestnet.usdcAddress, data: approve(MESSENGER) }, { to: MESSENGER, data: burn() }]), approval);
    await refused(payload([{ to: BaseSepolia.usdcAddress, data: approve(MESSENGER), value: 1n }, { to: MESSENGER, data: burn() }]), approval);
    // an approval before a call that is no venue's
    await refused(payload([{ to: BaseSepolia.usdcAddress, data: approve(MESSENGER) }, { to: OUTSIDER, data: "0x" }]), approval);
    // a lone approval, as with the kit's batching off
    await refused(payload([{ to: BaseSepolia.usdcAddress, data: approve(MESSENGER) }]), /a lone approval: leave the kit's batching on/);
  });

  it("sends a call that is no venue's by `op send --json`, and refuses what it cannot send whole", async () => {
    answer(included(MINT_TX));
    const r = await strategy().execute(payload([{ to: OUTSIDER, data: "0x1234", value: 5n }]), ctx);
    assert.equal(r.type === "broadcasted" && r.txHash, MINT_TX);
    assert.deepEqual(started(), [["op", "send", "--agent", baseCfg, "--target", OUTSIDER, "--wei", "5", "--data", "0x1234", "--json", "--env-file", join(dir, "base.env")]]);
    rmSync(join(dir, "calls.jsonl"), { force: true });
    await refused(payload([{ to: MESSENGER, data: burn(), value: 1n }]), /native value with a call at a venue of rules/);
    await refused(payload([{ to: OUTSIDER, data: "0x" }, { to: OUTSIDER, data: "0x" }, { to: OUTSIDER, data: "0x" }]), /a batch of 3 calls/);
    await refused(payload([{ to: MESSENGER, data: burn() }], OUTSIDER), /is not the account/);
    await refused({ ...payload([{ to: MESSENGER, data: burn() }]), chain: EthereumSepolia as never }, /no agent config for chain 11155111/);
  });

  // the lines agent-signer prints on its way to the chain, as on Base Sepolia on 2026-12-18
  const signedAndSent = (nonce: string, delivery: string) =>
    `nonce:          ${nonce}\ngas limits:     verification 300000, call 173719\npath:           permission (agent key)\ngas paid by:    the account\n` +
    `userOpHash:     ${USER_OP}\ndelivery:       ${delivery}\n`;

  it("declines what the mandate refused in validation, and forgets its nonce", async () => {
    const s = strategy();
    const refusal = `AA23 reverted (op 0), inner revert 0x3e4983f6${"0".repeat(64)}`;
    answer(
      // the EntryPoint's simulation of handleOps refused it: nothing was sent
      { code: 1, stderr: `${signedAndSent("0x7", "self-bundled via handleOps")}Error: EntryPoint rejected the operation: ${refusal}\n` },
      // a bundler's simulation refused it at the estimate: the key had signed nothing yet
      { code: 1, stderr: `nonce:          0x7\nError: the call was not made\n\nCaused by:\n    0: eth_estimateUserOperationGas\n    1: server returned an error response: error code -32500: ${refusal}\n` },
      included(BURN_TX, "0x7"),
    );
    for (let i = 0; i < 2; i++) {
      await assert.rejects(s.execute(payload([{ to: MESSENGER, data: burn() }]), ctx), (e: unknown) => {
        assert.ok(isSigningRejected(e), `refusal ${i}: ${String(e)}`);
        assert.match(JSON.stringify((e as { cause?: unknown }).cause), /refused by the account's on-chain mandate \(AgentPolicy\) in validation/);
        return true;
      });
    }
    // nothing is on its way, so the next attempts are new ones
    await s.execute(payload([{ to: MESSENGER, data: burn() }]), ctx);
    assert.ok(started().every((run) => !run.includes("--nonce")));
  });

  it("declines what the CLI refuses for the native budget before the key signs, and not after it signed once", () => {
    // the CLI's words, as `an_operation_the_native_budget_does_not_cover_is_refused_with_its_figures` gets them on a
    // local chain (signer/crates/agent-signer/tests/anvil_cli.rs)
    const budget = "Error: the mandate's native budget does not cover this operation, and nothing is signed. Its gas can cost 12 wei, 6 gas at the 2 wei per gas it offers\n";
    assert.equal(refusedForGood(`nonce:          0x7\n${budget}`, false), true);
    // the bundler took the first signature and wanted a higher price, which the budget does not cover: it holds the first
    assert.equal(refusedForGood(`${signedAndSent("0x7", "").replace(/delivery:.*\n/, "")}bundler wants maxPriorityFeePerGas ≥ 2 wei: repricing and signing once more\n${budget}`, false), false);
  });

  it("does not decline a bundler's refusal of the signed operation: the bundler holds it, and the retry reuses the nonce", async () => {
    const s = strategy();
    const p = payload([{ to: MESSENGER, data: burn() }]);
    // the CLI's words for a bundler that answers the signed operation with an error and has not delivered it, as
    // `calls_with_rules_under_a_mandate` gets them on a local chain (signer/crates/agent-signer/tests/anvil_cli.rs)
    const refusedBy = (word: string) =>
      `${signedAndSent("0x7", "").replace(/delivery:.*\n/, "")}Error: the call was not made. If nothing was sent (the calls were run first and one reverted, or the mandate refused), nothing was charged. ` +
      "If the operation was included and its execution reverted, what the call is charged was charged to the token's budget all the same, and is not given back: a budget is whole again when it renews, and a total counts it for good\n\nCaused by:\n" +
      `    0: the bundler refused operation ${USER_OP}, and the chain holds no such operation up to block 19. The bundler was given the signed operation all the same: ` +
      "one that does not keep its word could still deliver it while EntryPoint nonce 0x7 is unused. A retry passes `--nonce 0x7` (op send, op batch, order call), so that the two cannot both run\n" +
      `    1: eth_sendUserOperation\n    2: server returned an error response: error code -32500: ${word}\n`;
    answer({ code: 1, stderr: refusedBy("the operation is refused") }, included(BURN_TX, "0x7"));
    await assert.rejects(s.execute(p, ctx), (e: unknown) => {
      assert.ok(!isSigningRejected(e), `declined: ${String(e)}`);
      assert.ok(String(e).includes(`The operation may still be included (user operation ${USER_OP}, EntryPoint nonce 0x7)`), String(e));
      return true;
    });
    // the bundler may deliver it yet: the same step again is the same operation, made once at most
    await s.execute(p, ctx);
    const runs = started();
    assert.ok(!runs[0].includes("--nonce"));
    assert.deepEqual(runs[1].slice(8, 10), ["--nonce", "0x7"]);
    // the mandate's refusal is the bundler's word as well, when it comes only as its answer to the signed operation
    assert.equal(refusedForGood(refusedBy(`AA23 reverted (op 0), inner revert 0x3e4983f6${"0".repeat(64)}`), false), false);
  });

  it("does not decline an exit after a bundler accepted the operation: its outcome is unknown, and every retry reuses the nonce", async () => {
    const s = strategy();
    const p = payload([{ to: BaseSepolia.usdcAddress, data: approve(MESSENGER) }, { to: MESSENGER, data: burn() }]);
    answer(
      // accepted, then the receipt was not read in time: the operation may be included
      { code: 1, stderr: `${signedAndSent("0x9", "bundler accepted, waiting for inclusion")}Error: the call was not made. If nothing was sent (the calls were run first and one reverted, or the mandate refused), nothing was charged\n\nCaused by:\n    operation ${USER_OP} not included within 120s\n` },
      // its retry, refused by the venue's rules (paused since, say): not a decline either, the first attempt may stand
      { code: 1, stderr: `Error: the rules of the venue ${DECODER} refuse this call: its function is not listed, it is not as long as its rules, or an argument does not pass its rule\n\nCaused by:\n    server returned an error response: error code 3: execution reverted, data: "0xd5de8278${"0".repeat(63)}5"\n` },
      // and refused because the nonce was used: the first attempt was included
      { code: 1, stderr: "Error: the call was not made\n\nCaused by:\n    nonce 0x9 is already used: an operation with it was included (next is 0xa)\n" },
    );
    for (let i = 0; i < 3; i++) {
      await assert.rejects(s.execute(p, ctx), (e: unknown) => {
        assert.ok(!isSigningRejected(e), `attempt ${i}: declined: ${String(e)}`);
        assert.match(String(e), /The operation may still be included/);
        if (i === 0) assert.match(String(e), new RegExp(`user operation ${USER_OP}, EntryPoint nonce 0x9.*permission review`));
        return true;
      });
    }
    const runs = started();
    assert.ok(!runs[0].includes("--nonce"));
    assert.deepEqual(runs[1].slice(8, 10), ["--nonce", "0x9"]);
    assert.deepEqual(runs[2].slice(8, 10), ["--nonce", "0x9"]);
    // whatever the error after the acceptance names, a refusal's data among it, the operation went out
    const reverted = `${signedAndSent("0x9", "bundler accepted, waiting for inclusion")}Error: operation ${USER_OP} was included in tx ${BURN_TX} but its execution reverted: 0x3e4983f6${"0".repeat(64)}\n`;
    assert.equal(refusedForGood(reverted, false), false);
  });

  it("gives a retry of the same payload the nonce of its unfinished attempt, and a new payload none", async () => {
    const s = strategy();
    const p = payload([{ to: BaseSepolia.usdcAddress, data: approve(MESSENGER) }, { to: MESSENGER, data: burn() }]);
    // the first attempt chose nonce 0x5 and was stopped before it answered: not a refusal, the outcome unknown
    answer({ stderr: "nonce:          0x5\n", hangMs: 10_000 }, included(BURN_TX, "0x5"), included(BURN_TX, "0x6"));
    await assert.rejects(s.execute(p, ctx), (e: unknown) => !isSigningRejected(e) && /stopped before it answered/.test(String(e)));
    await s.execute(p, ctx);
    await s.execute(p, ctx);
    const runs = started();
    assert.equal(runs.length, 3);
    assert.ok(!runs[0].includes("--nonce"));
    assert.deepEqual(runs[1].slice(8, 10), ["--nonce", "0x5"]);
    // once included, the same payload again is a new burn: it takes the next free nonce
    assert.ok(!runs[2].includes("--nonce"));
  });

  it("declares no typed data, so the kit refuses it at dispatch", () => {
    assert.deepEqual(strategy().manifest, { name: "external", supportedPayloadFamilies: ["evm-calls"], broadcasts: true, atomicBatch: true });
  });

  it("starts nothing once the kit has cancelled", async () => {
    const stop = new AbortController();
    stop.abort();
    await assert.rejects(strategy().execute(payload([{ to: MESSENGER, data: burn() }]), { ...ctx, signal: stop.signal }));
    assert.deepEqual(started(), []);
  });
});
