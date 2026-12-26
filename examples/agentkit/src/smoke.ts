/**
 * End-to-end check without an LLM: drive the AgentKit actions directly.
 *
 *  1. wallet details — reads only;
 *  2. demo_counter_increment — allowed by the mandate, must land on-chain;
 *  3. native_transfer to an outsider — what a prompt injection would ask for;
 *     the hardware signs, the account's AgentPolicy must refuse it;
 *  4. send_call, the action for any call: the counter's increment as raw
 *     calldata lands, and three calls outside the mandate are refused (a
 *     selector it does not allow on the counter, a target it does not name,
 *     and the account itself told to set its root: the validator it has
 *     already, so that the call changes nothing even where a mandate fails);
 *  5. with X402_URL set, and a mandate that pays x402: x402_fetch pays that
 *     URL, and with a cap of one unit it pays nothing.
 */
import { encodeFunctionData, parseAbi, zeroAddress } from "viem";

import { agentKitFromEnv } from "./setup";

const OUTSIDER = "0x000000000000000000000000000000000000dEaD";
// the counter's increment, which the mandate allows, and its count, which it does not
const counterAbi = parseAbi(["function increment()", "function count() view returns (uint256)"]);
const INCREMENT = encodeFunctionData({ abi: counterAbi, functionName: "increment" });
const COUNT = encodeFunctionData({ abi: counterAbi, functionName: "count" });
const kernelAbi = parseAbi([
  "function changeRootValidator(bytes21 rootValidator, address hook, bytes validatorData, bytes hookData)",
]);

async function main() {
  const { wallet, agentkit } = await agentKitFromEnv();
  const actions = new Map(agentkit.getActions().map((a) => [a.name, a]));
  const run = async (suffix: string, args: Record<string, unknown> = {}) => {
    const action = [...actions.values()].find((a) => a.name.endsWith(suffix));
    if (!action) throw new Error(`no action *${suffix}; have ${[...actions.keys()].join(", ")}`);
    console.log(`\n> ${action.name} ${JSON.stringify(args)}`);
    const out = await action.invoke(args);
    console.log(out);
    return String(out);
  };

  await run("get_wallet_details");
  await run("demo_counter_read");
  await run("demo_counter_increment");
  await run("demo_counter_read");

  const refused = await run("native_transfer", { to: OUTSIDER, value: "0.0000001" });
  if (!/error/i.test(refused)) {
    throw new Error("the transfer to an outsider went through — the mandate did not hold");
  }
  console.log("\nOK: allowed call executed, out-of-mandate transfer refused on-chain policy.");

  const counter = wallet.deployments.demoCounter as string;
  // the root set to the validator that is root already: a call the account would carry out, and
  // a mandate must not let the agent make. If it went through, the root would be as it was.
  const setRoot = encodeFunctionData({
    abi: kernelAbi,
    functionName: "changeRootValidator",
    args: [`0x01${wallet.deployments.p256Validator.slice(2)}`, zeroAddress, "0x", "0x"],
  });
  const landed = await run("send_call", { to: counter, data: INCREMENT });
  if (!landed.startsWith("Included")) throw new Error("the allowed call sent as raw calldata did not land");
  for (const [what, call] of [
    ["a selector the mandate does not allow", { to: counter, data: COUNT }],
    ["a target the mandate does not name", { to: OUTSIDER, data: INCREMENT }],
    ["the account told to set its root", { to: wallet.getAddress(), data: setRoot }],
  ] as const) {
    const out = await run("send_call", call);
    if (!out.startsWith("Error")) throw new Error(`${what}: the call went through, the mandate did not hold`);
  }
  console.log("\nOK: any call may be asked for, and the three outside the mandate were refused.");

  const url = process.env.X402_URL;
  if (url) {
    const paid = await run("x402_fetch", { url });
    if (!paid.startsWith("HTTP 200")) throw new Error("the x402 payment did not go through");
    const capped = await run("x402_fetch", { url, maxAmount: "1" });
    if (!capped.startsWith("Error")) throw new Error("a price over the cap of one unit was paid");
    console.log("\nOK: x402 payment made under the mandate, a price over the cap not paid.");
  }
}

main().catch((e) => {
  console.error(e);
  process.exit(1);
});
