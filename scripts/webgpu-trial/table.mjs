// The medians of compare.sh's runs as a table: node table.mjs file.jsonl
import fs from 'node:fs';
const runs = fs.readFileSync(process.argv[2], 'utf8').trim().split('\n').map(JSON.parse);
const mid = (l) => [...l].sort((a, b) => a - b)[l.length >> 1];
console.log('| ms, median of the runs | runs | frame: fastest 5% | median | slowest 5% | main thread: fastest 5% | median | draw calls | start to smooth | load |\n|---|---|---|---|---|---|---|---|---|---|');
for (const name of new Set(runs.map((r) => r.name))) {
  const l = runs.filter((r) => r.name === name && !r.failed);
  if (!l.length) { console.log(`| ${name} | all failed |`); continue; }
  const m = (f) => mid(l.map(f));
  console.log(`| ${name} | ${l.length} | ${m((r) => r.frame.fastest)} | ${m((r) => r.frame.median)} (${l.map((r) => r.frame.median).join(', ')}) | ${m((r) => r.frame.p95)} | ${m((r) => r.main.fastest)} | ${m((r) => r.main.median)} | ${m((r) => r.draws)} | ${m((r) => r.smooth)} | ${Math.min(...l.map((r) => r.load))}-${Math.max(...l.map((r) => r.load))} |`);
}
