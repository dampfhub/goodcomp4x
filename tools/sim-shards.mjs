// Run disjoint simulator shards with atomic output files and restart support.
import { createHash } from 'node:crypto';
import fs from 'node:fs';
import path from 'node:path';
import { spawnSync } from 'node:child_process';

const [exeArg, directory, countArg, machineArg, divider, ...args] = process.argv.slice(2);
const count = Number(countArg);
const [machine, machines, extra] = (machineArg ?? '').split('/').map(Number);
if (!exeArg || !directory || divider !== '--' || !Number.isSafeInteger(count)
    || !Number.isSafeInteger(machine) || !Number.isSafeInteger(machines)
    || extra !== undefined || machine < 1 || machine > machines || machines > count
    || args.some(arg => ['--shard', '--help', '-h'].includes(arg))) {
  throw new Error('Usage: node tools/sim-shards.mjs EXE OUTPUT SHARDS MACHINE/MACHINES -- [simulate options]');
}

const exe = path.resolve(exeArg);
const out = path.resolve(directory);
const executableSha256 = createHash('sha256').update(fs.readFileSync(exe)).digest('hex');
const manifest = JSON.stringify({ executableSha256, count, args }, null, 2) + '\n';
fs.mkdirSync(out, { recursive: true });
const manifestFile = path.join(out, 'run.json');
try {
  fs.writeFileSync(manifestFile, manifest, { flag: 'wx' });
} catch (err) {
  if (err.code !== 'EEXIST') throw err;
  if (fs.readFileSync(manifestFile, 'utf8') !== manifest) {
    throw new Error('Output directory belongs to a different executable or simulation configuration');
  }
}

for (let shard = machine; shard <= count; shard += machines) {
  const stem = path.join(out, `shard-${String(shard).padStart(String(count).length, '0')}`);
  if (fs.existsSync(stem + '.csv')) continue;
  const lock = fs.openSync(stem + '.lock', 'wx');
  try {
    const partial = fs.openSync(stem + '.partial', 'w');
    try {
      const result = spawnSync(exe, ['simulate', ...args, '--shard', `${shard}/${count}`], {
        stdio: ['ignore', partial, 'inherit'],
      });
      if (result.error) throw result.error;
      if (result.status !== 0) throw new Error(`Shard ${shard} failed: ${result.status ?? result.signal}`);
    } finally {
      fs.closeSync(partial);
    }
    fs.renameSync(stem + '.partial', stem + '.csv');
  } finally {
    fs.closeSync(lock);
    fs.unlinkSync(stem + '.lock');
  }
}
