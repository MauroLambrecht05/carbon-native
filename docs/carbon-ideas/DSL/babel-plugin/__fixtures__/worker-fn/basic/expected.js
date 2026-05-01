import { __workerProxy } from "@carbon/dsl-runtime";
const double = __workerProxy("src/Spectrum#double");
export async function go() {
  return await double(21);
}
