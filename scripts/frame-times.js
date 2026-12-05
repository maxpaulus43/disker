const fs = require("fs");
const lines = fs.readFileSync(process.argv[2], "utf8").trim().split("\n").map((l) => JSON.parse(l));
const refresh = 1000 / lines[0].hz;
const times = lines.slice(1).map((l) => l.t);
const runs = [[times[0]]];
for (const t of times.slice(1)) {
  const run = runs[runs.length - 1];
  if (t - run[run.length - 1] > 50) runs.push([t]);
  else run.push(t);
}
console.log(`${lines[0].hz} Hz display, refresh ${refresh.toFixed(2)} ms`);
for (const run of runs.filter((r) => r.length > 2)) {
  const gaps = run.slice(1).map((t, i) => t - run[i]).sort((a, b) => a - b);
  const at = (q) => gaps[Math.min(gaps.length - 1, Math.floor(q * gaps.length))].toFixed(1);
  const span = run[run.length - 1] - run[0];
  console.log(`run at ${(run[0] / 1000).toFixed(2)}s: ${run.length} frames over ${span.toFixed(0)} ms (${((run.length - 1) / span * 1000).toFixed(0)} fps), gap p50 ${at(0.5)} p95 ${at(0.95)} max ${at(1)} ms`);
}
