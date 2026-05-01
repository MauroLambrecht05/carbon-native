native fn ping = my-plugin.ping;
native fn echo = my-plugin.echo;

export async function go() {
  const r = await echo({ message: "hi" });
  return r.length;
}
