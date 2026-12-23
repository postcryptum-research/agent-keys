// Start an unpacked bundle's server as a client starts it, and check what it answers.
//   node client.mjs <unpacked bundle> <agent config> <env file> <home> [<max_wei>]
// The command comes from the bundle's manifest through the mcpb library's own substitution, the
// code a client using that library runs. Sent over standard input: initialize, then tools/list,
// and with <max_wei> one send_call above it, which the server refuses before reaching a chain.
import { spawn } from "child_process";
import { readFileSync } from "fs";
import path from "path";
import { fileURLToPath } from "url";

const here = path.dirname(fileURLToPath(import.meta.url));
const { getMcpConfigForManifest } = await import(path.join(here, "node_modules/@anthropic-ai/mcpb/dist/index.js"));

const [ext, agent, envFile, home] = process.argv.slice(2, 6).map((p) => path.resolve(p));
const maxWei = process.argv[6];
const fail = (why) => {
  console.error(`client.mjs: ${why}`);
  process.exit(1);
};

const manifest = JSON.parse(readFileSync(path.join(ext, "manifest.json"), "utf8"));
const userConfig = { agent_config: agent, env_file: envFile, ...(maxWei === undefined ? {} : { max_wei: maxWei }) };
const cfg = await getMcpConfigForManifest({ manifest, extensionPath: ext, systemDirs: { HOME: home }, pathSeparator: "/", userConfig });
if (!cfg) fail("the library builds no command for the two files given");
console.log(`launch: ${JSON.stringify(cfg)}`);
// a ceiling left empty reaches the server as an empty variable, which it reads as unset
const wei = cfg.env?.AGENT_SIGNER_MCP_MAX_WEI;
if (wei !== (maxWei ?? "")) fail(`AGENT_SIGNER_MCP_MAX_WEI is ${JSON.stringify(wei)}, not ${JSON.stringify(maxWei ?? "")}`);

const requests = [
  { jsonrpc: "2.0", id: 1, method: "initialize", params: { protocolVersion: "2025-11-25", capabilities: {}, clientInfo: { name: "mcpb-smoke", version: "0" } } },
  { jsonrpc: "2.0", method: "notifications/initialized" },
  { jsonrpc: "2.0", id: 2, method: "tools/list" },
];
if (maxWei !== undefined) {
  const value = (BigInt(maxWei) + 1n).toString();
  requests.push({ jsonrpc: "2.0", id: 3, method: "tools/call", params: { name: "send_call", arguments: { target: "0x000000000000000000000000000000000000dEaD", value } } });
}

const child = spawn(cfg.command, cfg.args, { env: { HOME: home, PATH: "/usr/bin:/bin", ...cfg.env }, stdio: ["pipe", "pipe", "inherit"] });
let out = "";
child.stdout.on("data", (d) => (out += d));
child.on("close", (code) => {
  if (code !== 0) fail(`the server exited with ${code}`);
  const answers = new Map(out.trim().split("\n").map((line) => JSON.parse(line)).map((m) => [m.id, m]));
  const info = answers.get(1)?.result?.serverInfo;
  if (info?.name !== manifest.name) fail(`initialize: serverInfo ${JSON.stringify(info)}, the manifest names ${manifest.name}`);
  if (manifest.version !== info.version && !manifest.version.startsWith(`${info.version}-`)) {
    fail(`the manifest's version ${manifest.version} is not the server's ${info.version} or a pre-release of it`);
  }
  console.log(`initialize: ${info.name} ${info.version}, protocol ${answers.get(1).result.protocolVersion}`);
  const listed = (answers.get(2)?.result?.tools ?? []).map((t) => t.name);
  const named = manifest.tools.map((t) => t.name);
  if (listed.join() !== named.join()) fail(`tools/list gives ${listed.join(", ")}; the manifest names ${named.join(", ")}`);
  console.log(`tools/list: ${listed.join(", ")}`);
  if (maxWei !== undefined) {
    const result = answers.get(3)?.result;
    const text = result?.content?.[0]?.text ?? "";
    if (result?.isError !== true || !text.includes(`more than this server's AGENT_SIGNER_MCP_MAX_WEI ${maxWei}; nothing was signed`)) {
      fail(`send_call above max_wei ${maxWei} was not refused by the ceiling: ${JSON.stringify(answers.get(3))}`);
    }
    console.log(`send_call above max_wei: ${text}`);
  }
});
child.stdin.end(requests.map((m) => JSON.stringify(m)).join("\n") + "\n");
