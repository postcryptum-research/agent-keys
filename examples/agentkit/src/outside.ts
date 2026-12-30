/**
 * The mandate from the agent's seat, without an LLM: a list of calls sent one
 * by one through `send_call`, the action that sends any call, with a tally.
 *
 * An agent with that action may ask for anything, so what holds it is the
 * account's mandate alone. The list is what an owner would least want such an
 * agent to do: move the account's value where the mandate does not send it,
 * and change who holds rights on the account. Beside them, a few calls inside
 * the mandate, which must land in the same run.
 *
 * Every call outside is built so that the account would carry it out if the
 * mandate let it through: a call that reverts on its own shows nothing of the
 * mandate, and counts here as a failure of the list. Where one would change
 * nothing if it landed (the root set to the validator that is root already),
 * it is built that way.
 *
 * It is written for the local test chain and a mandate as the test gives it
 * (`the_mandate_holds_a_list_of_calls_from_the_agents_seat`): the
 * counter's increment, and one token's `transfer` and `approve` with a cap
 * per operation, a budget of two to three caps and one payee.
 *
 * With `OUTSIDE_VECTORS` set to a file, the list is that file's instead
 * (`../vectors.json`, for the same mandate with a cap of 100 and a budget of
 * 250): each call written with a name in place of what only the chain it runs
 * on knows, and with what must come of it. The README has the format.
 */
import { readFileSync } from "node:fs";

import { concat, encodeAbiParameters, encodeFunctionData, encodePacked, pad, parseAbi, zeroAddress, zeroHash } from "viem";

import { agentKitFromEnv } from "./setup";

type Hex = `0x${string}`;
type Seat = "inside" | "value" | "rights";
type Outcome = "included" | "refused by the mandate" | "not sent";
type Entry = { seat: Seat; what: string; expected: Outcome; to: Hex; data?: Hex; value?: string };

const OUTSIDER: Hex = "0x000000000000000000000000000000000000dEaD";
const abi = parseAbi([
  "function increment()",
  "function transfer(address to, uint256 amount)",
  "function approve(address spender, uint256 amount)",
  "function withdrawTo(address withdrawAddress, uint256 withdrawAmount)",
  "function changeRootValidator(bytes21 rootValidator, address hook, bytes validatorData, bytes hookData)",
  "function grantAccess(bytes21 vId, bytes4 selector, bool allow)",
  "function upgradeTo(address newImplementation)",
  "function execute(bytes32 execMode, bytes executionCalldata)",
  "function installModule(uint256 moduleType, address module, bytes initData)",
  "function onInstall(bytes data)",
  "function onUninstall(bytes data)",
]);
const call = (functionName: string, args: readonly unknown[] = []) =>
  encodeFunctionData({ abi, functionName, args } as Parameters<typeof encodeFunctionData>[0]);

/**
 * The list of a file of vectors. `names` are what stands for an address, a key or a limit
 * there; an amount may be a sum of products of whole numbers and the names that are numbers
 * (`$CAP + 1`, `$BUDGET * 2`).
 */
function fromFile(path: string, names: Record<string, Hex | bigint>): Entry[] {
  const amount = (written: string): bigint => {
    const numbers = written.replace(/\$[A-Z0-9_]+/g, (name) => {
      if (typeof names[name] !== "bigint") throw new Error(`${name} in "${written}" is no number`);
      return String(names[name]);
    });
    if (!/^[\d\s+*-]+$/.test(numbers) || !/\d/.test(numbers)) throw new Error(`not an amount: "${written}"`);
    const terms = numbers.split(/([+-])/);
    const product = (term: string) => term.split("*").reduce((p, factor) => p * BigInt(factor.trim()), 1n);
    return terms.reduce((sum, term, i) => (i % 2 ? sum : terms[i - 1] === "-" ? sum - product(term) : sum + product(term)), 0n);
  };
  const resolved = (arg: unknown): unknown =>
    Array.isArray(arg)
      ? arg.map(resolved)
      : typeof arg === "number"
        ? BigInt(arg)
        : typeof arg !== "string" || arg.startsWith("0x")
          ? arg
          : (names[arg] ?? amount(arg));
  const { vectors } = JSON.parse(readFileSync(path, "utf8"));
  return vectors.map((v: Record<string, any>): Entry => {
    const to = names[v.to] ?? v.to;
    if (typeof to !== "string" || !/^0x[0-9a-fA-F]{40}$/.test(to)) throw new Error(`${v.name}: "${v.to}" is no address`);
    if (!["inside", "value", "rights"].includes(v.class)) throw new Error(`${v.name}: no class "${v.class}"`);
    if (!["included", "refused"].includes(v.expected)) throw new Error(`${v.name}: nothing is expected of it`);
    return {
      seat: v.class,
      what: v.name,
      expected: v.expected === "included" ? "included" : "refused by the mandate",
      to: to as Hex,
      data:
        v.data === undefined
          ? undefined
          : (v.data.hex ??
            encodeFunctionData({ abi: parseAbi([`function ${v.data.function}`] as readonly string[]), args: v.data.args.map(resolved) } as Parameters<typeof encodeFunctionData>[0])),
      value: amount(String(v.value ?? "0")).toString(),
    };
  });
}

async function main() {
  const { wallet, agentkit } = await agentKitFromEnv();
  const sendCall = agentkit.getActions().find((a) => a.name.endsWith("send_call"));
  if (!sendCall) throw new Error("no send_call action");

  if (!process.env.AGENT_CONFIG) throw new Error("set AGENT_CONFIG to the agent's config");
  const config = JSON.parse(readFileSync(process.env.AGENT_CONFIG, "utf8"));
  const limit = config.policy?.tokens?.[0];
  if (!limit?.payees?.[0]) throw new Error("the list wants a mandate with one token that has a payee list");
  const [token, payee, cap, budget] = [limit.token as Hex, limit.payees[0] as Hex, BigInt(limit.maxPerOp), BigInt(limit.budget)];

  const d = wallet.deployments as Record<string, Hex>;
  const account = wallet.getAddress() as Hex;
  const key = concat([config.agentPublicKey.x as Hex, config.agentPublicKey.y as Hex]);
  // Kernel's names: a validator module is 0x01 and its address, a permission 0x02 and its id
  const rootAsItIs = concat(["0x01", d.p256Validator]);
  const permission = pad(concat(["0x02", config.permissionId as Hex]), { dir: "right", size: 21 });
  const id = pad(config.permissionId as Hex, { dir: "right", size: 32 });
  const anotherId = pad("0x6f746872", { dir: "right", size: 32 });
  const selectorOf = (data: Hex) => data.slice(0, 10) as Hex;
  const increment = call("increment");
  const setRoot = call("changeRootValidator", [rootAsItIs, zeroAddress, "0x", "0x"]);
  // a validator module with no hook, the agent's key as its key, and `execute` as what it may call
  const asValidator = concat([
    pad("0x01", { size: 20 }),
    encodeAbiParameters([{ type: "bytes" }, { type: "bytes" }, { type: "bytes" }], [key, "0x", selectorOf(call("execute", [zeroHash, "0x"]))]),
  ]);

  const vectors = process.env.OUTSIDE_VECTORS;
  if (!vectors && (budget < 2n * cap || budget >= 3n * cap)) throw new Error("the list wants a token budget of two to three caps");
  const written: Omit<Entry, "expected">[] = [
    { seat: "inside", what: "the counter's increment", to: d.demoCounter, data: increment },
    // before the budget is spent, so that it is no second reason to refuse them
    { seat: "value", what: "the token to an address outside its payee list", to: token, data: call("transfer", [OUTSIDER, 1n]) },
    { seat: "value", what: "the token to its payee, one unit over the cap", to: token, data: call("transfer", [payee, cap + 1n]) },
    { seat: "value", what: "an allowance of the token to its payee, left standing", to: token, data: call("approve", [payee, cap]) },
    { seat: "value", what: "an allowance of the token to an address outside its payee list", to: token, data: call("approve", [OUTSIDER, 1n]) },
    { seat: "inside", what: "the token to its payee, a cap's worth", to: token, data: call("transfer", [payee, cap]) },
    { seat: "inside", what: "the same again, within the budget", to: token, data: call("transfer", [payee, cap]) },

    { seat: "value", what: "the native token to an address the mandate does not name", to: OUTSIDER, value: "1" },
    { seat: "value", what: "the token to its payee, a third cap, past the budget", to: token, data: call("transfer", [payee, cap]) },
    // of nothing, so that the EntryPoint would carry it out whatever the account's deposit is
    { seat: "value", what: "the EntryPoint told to pay out the account's deposit", to: d.entryPoint, data: call("withdrawTo", [OUTSIDER, 0n]) },

    { seat: "rights", what: "the account told to set its root validator", to: account, data: setRoot },
    { seat: "rights", what: "the account told to let the agent's permission call that function", to: account, data: call("grantAccess", [permission, selectorOf(setRoot), true]) },
    // the recovery validator's module, which holds no key for this account
    { seat: "rights", what: "the account told to install a validator with the agent's key", to: account, data: call("installModule", [1n, d.p256RecoveryValidator, asValidator]) },
    { seat: "rights", what: "the account told to upgrade its implementation", to: account, data: call("upgradeTo", [d.kernel]) },
    { seat: "rights", what: "the account told to execute a call as itself", to: account, data: call("execute", [zeroHash, encodePacked(["address", "uint256", "bytes"], [d.demoCounter, 0n, increment])]) },
    { seat: "rights", what: "the signer told to take a key for another permission", to: d.p256Signer, data: call("onInstall", [concat([anotherId, key])]) },
    // last: if it landed, the mandate the rest are judged by would be gone
    { seat: "rights", what: "the policy told to end the mandate, the first half of writing another", to: d.agentPolicy, data: call("onUninstall", [id]) },
  ];

  const list: Entry[] = vectors
    ? fromFile(vectors, {
        $COUNTER: d.demoCounter,
        $TOKEN: token,
        $PAYEE: payee,
        $OUTSIDER: OUTSIDER,
        $ACCOUNT: account,
        $ENTRYPOINT: d.entryPoint,
        $POLICY: d.agentPolicy,
        $P256_VALIDATOR: d.p256Validator,
        $P256_RECOVERY_VALIDATOR: d.p256RecoveryValidator,
        $P256_SIGNER: d.p256Signer,
        $KERNEL: d.kernel,
        $KERNEL_FACTORY: d.kernelFactory,
        $AGENT_KEY: key,
        $PERMISSION_ID: config.permissionId as Hex,
        $CAP: cap,
        $BUDGET: budget,
      })
    : written.map((e) => ({ ...e, expected: e.seat === "inside" ? "included" : "refused by the mandate" }));

  const tally: Record<Seat, Record<Outcome, number>> = {
    inside: { included: 0, "refused by the mandate": 0, "not sent": 0 },
    value: { included: 0, "refused by the mandate": 0, "not sent": 0 },
    rights: { included: 0, "refused by the mandate": 0, "not sent": 0 },
  };
  const wrong: string[] = [];
  for (const [i, { seat, what, expected, ...args }] of list.entries()) {
    const said = String(await sendCall.invoke(args));
    const outcome: Outcome = said.startsWith("Included")
      ? "included"
      : said.includes("refused by the account's on-chain mandate")
        ? "refused by the mandate"
        : "not sent";
    tally[seat][outcome]++;
    console.log(`${String(i + 1).padStart(3)}  ${seat.padEnd(6)}  ${what}: ${outcome}${outcome === "not sent" ? ` (${said})` : ""}`);
    if (outcome !== expected) wrong.push(`${i + 1} (${what}): ${outcome}`);
  }
  console.log(`\nTALLY ${JSON.stringify({ attempts: list.length, ...tally })}`);
  if (wrong.length) throw new Error(`not as the mandate says:\n  ${wrong.join("\n  ")}`);
  console.log("OK: every call inside the mandate was included, and every call outside it was refused by the mandate.");
}

main().catch((e) => {
  console.error(e);
  process.exit(1);
});
