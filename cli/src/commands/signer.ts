import { log, c } from "../log.ts";
import { run } from "../spawn.ts";
import { dirname } from "path";
import { fileURLToPath } from "url";

const __dirname = dirname(fileURLToPath(import.meta.url));
const TOOLS_DIR = new URL("../../tools", import.meta.url).pathname;

export async function signerCommand(rest: string[]): Promise<number> {
  if (rest.length === 0) {
    printSignerHelp();
    return 0;
  }

  const subcommand = rest[0];
  const args = rest.slice(1);

  const signerBinary = `${TOOLS_DIR}/carbon-signer`;

  try {
    switch (subcommand) {
      case "generate": {
        return await run(signerBinary, ["generate", ...args]);
      }
      case "sign": {
        return await run(signerBinary, ["sign", ...args]);
      }
      case "verify": {
        return await run(signerBinary, ["verify", ...args]);
      }
      case "rotate": {
        return await run(signerBinary, ["rotate", ...args]);
      }
      case "--help":
      case "-h":
      case "help":
        printSignerHelp();
        return 0;
      default:
        log.error(`unknown signer subcommand: ${c.red(subcommand)}`);
        printSignerHelp();
        return 1;
    }
  } catch (e) {
    log.error(`signer failed: ${e?.message ?? String(e)}`);
    return 1;
  }
}

function printSignerHelp() {
  console.log(`
${c.bold("carbon signer")} — Ed25519 signing and key management

${c.bold("Usage:")}
  carbon signer <subcommand> [options]

${c.bold("Subcommands:")}
  ${c.cyan("generate")}  Generate a new keypair
                    --name <name>       Name for the keypair
                    --out <dir>         Output directory (default: ~/.carbon/keys)

  ${c.cyan("sign")}      Sign a file with your private key
                    <file>              File to sign
                    --key <path>        Private key file
                    --purpose app|plugin  Purpose of the signature

  ${c.cyan("verify")}    Verify a file signature
                    <file>              File to verify
                    --sig <path>        Signature file
                    --pubkey <path>     Public key file

  ${c.cyan("rotate")}    Rotate your keypair
                    --key <path>        Current private key file
                    --out <dir>         Output directory

${c.bold("Examples:")}
  ${c.dim("$")} carbon signer generate --name myapp
  ${c.dim("$")} carbon signer sign bundle.bin --key myapp.key
  ${c.dim("$")} carbon signer verify bundle.bin --pubkey myapp.pub
`);
}
