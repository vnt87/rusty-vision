export type SceneLine = { speakerName: string; text: string; startSec: number; endSec: number };

export function dialogueText(lines: SceneLine[]) {
  return lines.map(l => l.speakerName + ': ' + l.text).join('\n');
}

// Validate before the draft is committed or a project/paid job is created.
export function lineProblem(lines: SceneLine[], seconds: number): string | undefined {
  let last = 0;
  for (const [i, line] of lines.entries()) {
    if (!line.speakerName.trim() || !line.text.trim() || /[\r\n]/.test(line.speakerName + line.text)) {
      return 'Line ' + (i + 1) + ' is missing a speaker or text, or contains a line break.';
    }
    if (!Number.isFinite(line.startSec) || !Number.isFinite(line.endSec) || line.startSec < last ||
        line.endSec > seconds || line.endSec - line.startSec < 0.35) {
      return 'Line ' + (i + 1) + ' is timed outside the shot or overlaps the previous line.';
    }
    last = line.endSec;
  }
}

export function speechUnits(text: string) {
  return (text.match(/[a-z]+(?:['’][a-z]+)*/gi)?.length ?? 0) * 1.6 +
    (text.replace(/[a-z]+/gi, '').match(/[\p{L}\p{N}]/gu)?.length ?? 0);
}

export function editedLines(dialogue: string, original: SceneLine[], seconds: number) {
  if (!dialogue.trim()) return [];
  const rows = dialogue.split(/\r?\n/).map(t => t.trim()).filter(Boolean).map((line, i) => {
    const fields = /^([^:]{1,64}):\s*(.+)$/.exec(line);
    const speakerName = fields?.[1].trim() || original[i]?.speakerName;
    if (!speakerName) throw new Error('Write each line as “Character: dialogue”.');
    return { speakerName, text: fields?.[2].trim() || line };
  });
  const timed = rows.map((line, i) => ({ ...original[i], ...line }));
  if (rows.length === original.length && !lineProblem(timed, seconds) &&
      timed.every((line, i) => line.text === original[i].text ||
        speechUnits(line.text) <= 6 * (line.endSec - line.startSec))) return timed;
  const weights = rows.map(line => Math.max(3, speechUnits(line.text)));
  const total = weights.reduce((s, x) => s + x, 0);
  const window = seconds - 0.5 - 0.15 * (rows.length - 1);
  if (total > window * 5.5) throw new Error('This dialogue cannot be said within the shot duration. Please trim it.');
  let cursor = 0.25;
  return rows.map((row, i) => {
    const startSec = cursor;
    cursor += window * weights[i] / total;
    const endSec = cursor;
    cursor += 0.15;
    return { ...row, startSec: +startSec.toFixed(2), endSec: +endSec.toFixed(2) };
  });
}

export function sceneSound(lines: SceneLine[]) {
  return [
    'Record one consistent location sound for the whole take, keeping footsteps, breathing and room tone; no music, overlaid captions or watermarks. Text and numbers on props named in the script must appear exactly and in order.',
    lines.length ? 'Below is the timed Vietnamese dialogue. Say each line once, keeping forms of address, and do not read the role labels. Bind speaker and voice by the timing: only the speaker\'s mouth moves on screen, inner monologue and off-screen voices move no mouth, and others react with action.' : 'No dialogue, no narration.',
    ...lines.map(l => l.startSec + '–' + l.endSec + 's ' + l.speakerName + ': “' + l.text + '”'),
  ].join('\n');
}
