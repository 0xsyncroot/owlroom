// Makes owlroom.wav, the sound of Owlroom's notifications: an owl that calls
// three times, two short and one long. Run it after a change here:
//   node assets/sounds/make.mjs
//
// 16 bits, one channel, not compressed: Windows plays that straight from
// memory, without a decoder.
import { writeFileSync } from "node:fs";

const RATE = 22050;
const SECONDS = 0.85;
/** About as loud as the notifications of Windows. */
const PEAK = 0.26;
/** When it starts, how high it is in Hz, how long it is held, how fast it
 *  ends, how loud. */
const CALLS = [
  [0.0, 523.25, 0.07, 0.022, 0.8],
  [0.155, 523.25, 0.07, 0.022, 0.85],
  [0.31, 698.46, 0.2, 0.075, 1],
];
/** Above the tone itself. Few and weak, so it stays hollow like a hoot. */
const OVERTONES = [1, 0.3, 0.14, 0.05];

// The same noise each time, so the file only changes when the sound does.
let seed = 20261226;
const noise = () => {
  seed = (Math.imul(seed, 1664525) + 1013904223) >>> 0;
  return seed / 2 ** 31 - 1;
};

const out = new Float64Array(Math.round(RATE * SECONDS));
for (const [start, pitch, held, ends, loud] of CALLS) {
  const from = Math.round(start * RATE);
  let phase = 0;
  let breath = 0;
  for (let i = 0; from + i < out.length; i++) {
    const t = i / RATE;
    // It slides up into the tone and sinks a little when the breath ends.
    const slide = 1 - 0.09 * Math.exp(-t / 0.018) - 0.02 * Math.min(1, Math.max(0, t - held) / 0.15);
    phase += (2 * Math.PI * pitch * slide) / RATE;
    const swell = 1 - Math.exp(-t / 0.007);
    const fade = Math.exp(-t / 0.7 - Math.max(0, t - held) / ends);
    let tone = 0;
    OVERTONES.forEach((level, n) => (tone += level * Math.sin((n + 1) * phase)));
    // A small knock, as on wood, so that it is heard in a loud room.
    const knock = 0.22 * Math.exp(-t / 0.011) * Math.sin(2 * Math.PI * pitch * 3.93 * t);
    breath += 0.25 * (noise() - breath);
    out[from + i] += loud * (swell * fade * (tone + 0.05 * breath) + knock);
  }
}

// A little room around it.
for (const [delay, level] of [[0.031, 0.16], [0.047, 0.12], [0.071, 0.08]]) {
  const back = Math.round(delay * RATE);
  for (let i = back; i < out.length; i++) out[i] += level * out[i - back];
}

const top = out.reduce((most, x) => Math.max(most, Math.abs(x)), 0);
const ending = Math.round(0.06 * RATE);
const file = Buffer.alloc(44 + out.length * 2);
file.write("RIFF", 0);
file.writeUInt32LE(36 + out.length * 2, 4);
file.write("WAVEfmt ", 8);
file.writeUInt32LE(16, 16);
file.writeUInt16LE(1, 20); // PCM
file.writeUInt16LE(1, 22); // channels
file.writeUInt32LE(RATE, 24);
file.writeUInt32LE(RATE * 2, 28);
file.writeUInt16LE(2, 32);
file.writeUInt16LE(16, 34);
file.write("data", 36);
file.writeUInt32LE(out.length * 2, 40);
out.forEach((x, i) => {
  const close = Math.min(1, (out.length - 1 - i) / ending);
  file.writeInt16LE(Math.round((x / top) * PEAK * close * 32767), 44 + i * 2);
});
writeFileSync(new URL("owlroom.wav", import.meta.url), file);
