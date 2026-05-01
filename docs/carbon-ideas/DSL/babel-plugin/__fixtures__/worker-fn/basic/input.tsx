worker fn double(x: number): number {
  return x * 2;
}

export async function go() {
  return await double(21);
}
