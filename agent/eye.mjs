#!/usr/bin/env node
/**
 * Uncanny Eye — simple CLI client for the desktop agent API.
 *
 * Usage:
 *   node agent/eye.mjs state
 *   node agent/eye.mjs emotions
 *   node agent/eye.mjs emotion awe 0.9
 *   node agent/eye.mjs pulse suspicion 0.8 3
 *   node agent/eye.mjs gaze 0.4 -0.1
 *   node agent/eye.mjs blink
 *   node agent/eye.mjs appearance pupilShape=expressive iris=celestial-jade anatomy=feminine
 *   node agent/eye.mjs command "emotion curiosity"
 *   node agent/eye.mjs menu
 */
const BASE = process.env.UNCANNY_EYE_URL || `http://127.0.0.1:${process.env.UNCANNY_EYE_PORT || 47821}`;

async function api(path, options) {
  const res = await fetch(`${BASE}${path}`, options);
  const text = await res.text();
  let json;
  try {
    json = JSON.parse(text);
  } catch {
    json = { raw: text };
  }
  if (!res.ok) {
    throw new Error(json.error || `HTTP ${res.status}: ${text}`);
  }
  return json;
}

function post(path, body) {
  return api(path, {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify(body ?? {}),
  });
}

function toValue(raw) {
  if (raw === 'true') return true;
  if (raw === 'false') return false;
  if (raw !== '' && !Number.isNaN(Number(raw))) return Number(raw);
  return raw;
}

const [cmd, ...args] = process.argv.slice(2);

(async () => {
  switch (cmd) {
    case 'state':
      console.log(JSON.stringify(await api('/state'), null, 2));
      break;
    case 'health':
      console.log(JSON.stringify(await api('/health'), null, 2));
      break;
    case 'emotions':
      console.log(JSON.stringify(await api('/emotions'), null, 2));
      break;
    case 'emotion': {
      if (!args[0]) throw new Error('usage: eye.mjs emotion <id> [intensity]');
      const body = { action: 'emotion', emotion: args[0] };
      if (args[1] !== undefined) body.intensity = Number(args[1]);
      console.log(JSON.stringify(await post('/command', body), null, 2));
      break;
    }
    case 'pulse': {
      if (!args[0]) throw new Error('usage: eye.mjs pulse <id> [strength] [decay_sec]');
      const body = { action: 'pulse_emotion', emotion: args[0] };
      if (args[1] !== undefined) body.strength = Number(args[1]);
      if (args[2] !== undefined) body.decay_sec = Number(args[2]);
      console.log(JSON.stringify(await post('/command', body), null, 2));
      break;
    }
    case 'gaze': {
      const body = { action: 'gaze', x: Number(args[0] ?? 0), y: Number(args[1] ?? 0) };
      console.log(JSON.stringify(await post('/command', body), null, 2));
      break;
    }
    case 'blink': {
      const body = { action: 'blink' };
      if (args.includes('double')) body.double = true;
      if (args[0] && !Number.isNaN(Number(args[0]))) body.slow = Number(args[0]);
      console.log(JSON.stringify(await post('/command', body), null, 2));
      break;
    }
    case 'tear':
      console.log(JSON.stringify(await post('/command', { action: 'tear' }), null, 2));
      break;
    case 'startle':
      console.log(JSON.stringify(await post('/command', { action: 'startle', intensity: Number(args[0] ?? 0.9) }), null, 2));
      break;
    case 'poke':
      console.log(JSON.stringify(await post('/command', { action: 'poke' }), null, 2));
      break;
    case 'reset':
      console.log(JSON.stringify(await post('/command', { action: 'reset' }), null, 2));
      break;
    case 'menu':
      console.log(JSON.stringify(await post('/command', { action: 'menu' }), null, 2));
      break;
    case 'appearance':
    case 'config': {
      const body = { action: 'config' };
      for (const arg of args) {
        const idx = arg.indexOf('=');
        if (idx <= 0) throw new Error(`expected key=value, got: ${arg}`);
        body[arg.slice(0, idx)] = toValue(arg.slice(idx + 1));
      }
      if (Object.keys(body).length === 1) throw new Error('usage: eye.mjs appearance key=value ...');
      console.log(JSON.stringify(await post('/command', body), null, 2));
      break;
    }
    case 'command': {
      const text = args.join(' ').trim();
      if (!text) throw new Error('usage: eye.mjs command "<text>"');
      console.log(JSON.stringify(await post('/command', { action: 'command', text }), null, 2));
      break;
    }
    default:
      console.log(`Uncanny Eye CLI — ${BASE}

Commands:
  state
  health
  emotions
  emotion <id> [intensity]
  pulse <id> [strength] [decay_sec]
  gaze <x> <y>
  blink [slow|double]
  tear | startle [intensity] | poke | reset | menu
  appearance key=value ...   (e.g. pupilShape=expressive iris=celestial-jade)
  config key=value ...
  command "<text>"
`);
      if (cmd && cmd !== 'help' && cmd !== '--help') process.exitCode = 1;
  }
})().catch((err) => {
  console.error(`[uncanny-eye] ${err.message}`);
  process.exitCode = 1;
});
