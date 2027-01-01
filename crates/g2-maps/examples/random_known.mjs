// Runs random_known.wasm: a panic there is a trap here, and ends this with an error.
import { readFile } from "node:fs/promises";

const { instance } = await WebAssembly.instantiate(await readFile(process.argv[2]), {});
const start = performance.now();
if (instance.exports.main(0, 0) !== 0) throw new Error("it didn't finish");
console.log(`the known random maps come out the same in WebAssembly (${Math.round(performance.now() - start)} ms)`);
