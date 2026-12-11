// Lesson flow for one disc: the core decides what is open; this only gathers the installed discs.

import { flowGet, outline } from "./core";
import { listDiscs, readText } from "./store";
import type { Disc, Flow } from "./types";

export async function flowFor(disc: Disc, courseJson: string): Promise<Flow> {
  const installed: { disc: Disc; lessons: string[] }[] = [];
  for (const d of await listDiscs()) {
    if (d.id === disc.id) continue;
    const c = await readText(d.id, "content/course.json");
    if (c) installed.push({ disc: d.disc, lessons: outline(c).lessons.map((l) => l.key) });
  }
  return flowGet(disc, courseJson, installed);
}
