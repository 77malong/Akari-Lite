// Optional offline companion for window.ps1. Draw whole player histories,
// never independent games or repeated forecast times from the same match.
const { readFileSync } = require("node:fs");
const { join } = require("node:path");
const clock = process.argv.includes("--clock");
const context = process.argv.includes("--context");
const report = context ? "context036.json" : clock ? "clock035.json" : "forecast.json";
const data = JSON.parse(readFileSync(join(__dirname, "../../.build/jungle-200", report), "utf8"));
function comparison(stage, mode, bottom = false, key = "hit") {
  return x => {
    const model = x.context036[stage][mode];
    return [model[key], bottom ? model.bottom : x.clock035[stage][mode][key], model.n];
  };
}
const metrics = context ? {
  early035: comparison("early", "games"),
  earlyBot: comparison("early", "games", true),
  late035: comparison("late", "minutes"),
  lateBot: comparison("late", "minutes", true),
  timeEarly: comparison("early", "peak", false, "events"),
  timeLate: comparison("late", "peak", false, "events"),
  peakEarly: comparison("early", "peak"),
  peakLate: comparison("late", "peak"),
} : clock ? {
  early034: x => [x.early.games.clock035.hit, x.early.games.phase034.hit, x.early.games.n],
  earlyBot: x => [x.early.games.clock035.hit, x.early.games.bottom, x.early.games.n],
  late034: x => [x.late.candidates.clock035.hit, x.late.candidates.phase034.hit, x.late.candidates.n],
  lateBot: x => [x.late.candidates.clock035.hit, x.late.candidates.bottom, x.late.candidates.n],
} : {
  lane: x => [x.direction.one, x.direction.bottom],
  phase: x => [x.direction.phase, x.direction.bottom],
  minute: x => [x.seconds60.hit, x.seconds60.bottom_120],
  three: x => [x.seconds180.hit, x.seconds180.bottom_120],
  pace: x => [x.clear24.exact, x.clear24.fixed],
  all: x => [x.clear24.joint180_hits, x.clear24.joint180_fixed],
};
function summarize(set, metric) {
  const players = set.per_player.filter(x => (clock || context ? x.n : x.direction.n) > 0);
  const groups = players.map(x => {
    const [a, b, n = x.direction.n] = metric(x);
    return { n, delta: a - b };
  });
  let seed = 827;
  const sample = () => {
    seed = (Math.imul(1664525, seed) + 1013904223) >>> 0;
    return groups[Math.floor(groups.length * seed / 4294967296)];
  };
  const trials = Array.from({ length: 10000 }, () => {
    let n = 0, d = 0;
    for (let j = 0; j < groups.length; ++j) {
      const row = sample();
      n += row.n;
      d += row.delta;
    }
    return 100 * d / n;
  }).sort((a, b) => a - b);
  const split = [1, 0, -1].map(k => groups.filter(g => Math.sign(g.delta) === k).length);
  const [a,b,n = set.all.direction.n] = metric(set.all);
  return [a,b, (100 * (a - b) / n).toFixed(2),
    trials[249].toFixed(2),trials[9749].toFixed(2),split.join("/")].join("  ");
}
for (const name of ["latest", "earlier"]) {
  console.log(name, "hits  baseline  delta_pp  p2.5  p97.5  players_plus/equal/minus");
  for (const [key, metric] of Object.entries(metrics)) {
    console.log(key.padEnd(8), summarize(data[name],metric));
  }
}
