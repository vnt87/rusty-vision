---
name: film-direction
description: Direct a whole short film on the canvas - ad, product film, teaser, trailer or explainer - from the brief through pacing, shot joins and sound to a checked export. Use when the user wants a finished film, a launch video or a promo, or asks why a cut feels slow, flat or disjointed. For the camera work of a single shot use cinematic-shot-designer.
---

# Film Direction

Plan a film a viewer can follow with the sound off, build it on the canvas, and check the exported file before calling it done.

## 1. Execution and cost boundary

- **Boundary**: `full-pipeline-confirm`.
- Plan first at no cost: brief, shot list, sound plan and cost estimate.
- Wait for explicit approval before `opentv_run_node` or `opentv_run_workflow`.
- Reviewing a cut (`opentv_check_film`, `opentv_inspect_media`) costs nothing.

## 2. Brief

Settle these in a few lines. Ask only for what you cannot infer.

1. What the film is about, in one sentence.
2. Who watches it and where (this decides the aspect ratio).
3. The one thing they should remember.
4. Format and length, from the table in [references/pacing.md](references/pacing.md).
5. Material the user already has: product photos, characters, footage, music. Real products need the user's own pictures.

Never invent customer names, quotes or figures and present them as real.

## 3. Story and shot list

- Show the start, a few connected changes and the result. Keep one recognizable subject or object through them.
- Open on a visible change specific to the subject, within the first 2 seconds. No title card, no slow establishing shot.
- One subject and one thing to read per shot.
- For every cut, write what carries across it: a shape, a position, a movement, a sound, or a line that finishes. If nothing carries, make it a hard cut on a musical beat.
- Change shot size or angle between neighbours.
- End on a still, readable picture and let the music ring out.

Deliver a table with one row per shot: time, what is seen, what moves, the join into the next, on-screen words, sound. Then follow [references/pacing.md](references/pacing.md).

## 4. Build

- Wire one image keyframe and one video node per shot with `opentv_batch_build_workflow`. Reuse the same reference picture for a recurring subject.
- Ask the models for clean pictures. Put words on screen as subtitles when assembling; generated lettering is often wrong.
- Give each video node one action and one camera move.
- Join with `opentv_stitch_video`, marking audio as `bgm`, `voiceover` or `sfx`. Export dips the music under a voiceover, fades it out and levels the loudness.

Sound choices are in [references/sound.md](references/sound.md).

## 5. Check the export

1. Run `opentv_check_film` on the final video.
2. Open the contact sheet at `sheetPath`. Look for repeated compositions, a subject that changes appearance, and a weak first or last frame.
3. Go through each warning. A held still picture can be intended; a black first frame rarely is.
4. Report what you changed, what you left and why. The check cannot judge whether the film is good, and you cannot hear it: ask the user to listen once before publishing.

If the user dislikes a passage, give the time, what a viewer notices there and one proposed repair. Keep the shots they approved.
