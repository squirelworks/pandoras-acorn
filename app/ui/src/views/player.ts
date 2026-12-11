// Basic L1 lesson player: given acts are shown (text, image, sound);
// challenge acts hide the text and ask the learner to type it or to choose
// (picture / listen-and-choose), as the core's exercise plan decides.

import { settings, checkAnswer, completeLesson, exercisePlan, lessonView, recordAct, recordSpeak, reviewAnswer, reviewSession, speechScore, textRuby } from "../core";
import { h, mount } from "../dom";
import { backArrow, foldLabel, t } from "../i18n";
import { attachKeyboard, chooseProfile, loadTables, type KeyboardData } from "../keyboard";
import { decodeUrl, startRecording } from "../audio";
import { discFontFamily, mediaUrl } from "../media";
import { glossOf, loadExtras } from "../extras";
import { go } from "../router";
import { flowFor } from "../flow";
import { getDisc, readText } from "../store";
import type { ActView, Disc, Exercise } from "../types";

/** Letters the learner may not have on their keyboard, taken from this lesson's answers. */
export function extraLetters(acts: ActView[]): string[] {
  const set = new Set<string>();
  for (const a of acts)
    for (const ans of a.answers)
      for (const ch of ans.normalize("NFC")) {
        if (/\s|\p{P}/u.test(ch)) continue;
        if (/^[A-Za-z0-9]$/.test(ch)) continue;
        set.add(ch);
      }
  return [...set].sort();
}

/** One thing to show: an act in a lesson, with the form the core chose for it. */
interface Step {
  act: ActView;
  ex?: Exercise;
  lessonKey: string;
}

interface Mode {
  kind: "lesson" | "review";
  /** Where Back and Done go. */
  back: string;
  /** When this play began (only answers since then rate the lesson's cards). */
  since: number;
  lessonKey?: string;
}

export async function playerView(root: HTMLElement, discId: string, lessonKey: string): Promise<void> {
  const entry = await getDisc(discId);
  if (!entry) return go("");
  const courseJson = (await readText(discId, "content/course.json")) ?? "{}";
  const view = lessonView(courseJson, lessonKey);
  const seed = crypto.getRandomValues(new Uint32Array(1))[0];
  const plan = new Map(exercisePlan(courseJson, lessonKey, seed).map((e) => [e.act_key, e]));
  const steps: Step[] = view.acts.map((act) => ({ act, ex: plan.get(act.key), lessonKey }));
  await runSteps(root, discId, steps, { kind: "lesson", back: `disc/${encodeURIComponent(discId)}`, since: Date.now(), lessonKey });
}

/** A spaced-review session: the cards that are due (or, with `practise`, any learned card). */
export async function reviewView(root: HTMLElement, discId: string, lessons?: string[], practise = false, unitId?: string): Promise<void> {
  const entry = await getDisc(discId);
  if (!entry) return go("");
  const courseJson = (await readText(discId, "content/course.json")) ?? "{}";
  if (unitId) lessons = (await flowFor(entry.disc, courseJson)).units.find((u) => u.unit_id === unitId)?.lessons;
  const seed = crypto.getRandomValues(new Uint32Array(1))[0];
  const s = await reviewSession(entry.disc, courseJson, seed, lessons, practise);
  const back = `disc/${encodeURIComponent(discId)}`;
  if (s.items.length === 0) {
    mount(root, h("button", { class: "link", onclick: () => go(back) }, `${backArrow()} ${t("back")}`), h("h2", {}, t("reviewTitle")), h("p", {}, t("nothingDue")));
    return;
  }
  const steps: Step[] = s.items.map((it) => ({ act: it.act, ex: it.exercise, lessonKey: it.lesson_key }));
  await runSteps(root, discId, steps, { kind: "review", back, since: Date.now() });
}

async function runSteps(root: HTMLElement, discId: string, steps: Step[], mode: Mode): Promise<void> {
  const entry = await getDisc(discId);
  if (!entry) return go("");
  const disc = entry.disc;
  const lessonKey = mode.lessonKey ?? "";
  const courseJson = (await readText(discId, "content/course.json")) ?? "{}";
  const profileJson = (await readText(discId, "runtime_profile.json")) ?? "{}";
  const profile = JSON.parse(profileJson) as {
    font_chain?: { file?: string; scripts?: string[] }[];
    fold?: { profiles?: Record<string, unknown> };
    keyboard?: KeyboardData;
    speech_script?: string;
    scripts?: Record<string, { direction?: string; ruby?: { type?: string; aligned_script: string } }>;
  };
  const dirOf = (script: string): string => profile.scripts?.[script]?.direction ?? (script === profile.speech_script ? disc.direction : "ltr");
  const font = await discFontFamily(discId, profile, profile.speech_script ?? "");
  const scriptFonts = new Map<string, string>();
  for (const s of new Set((profile.font_chain ?? []).flatMap((f) => f.scripts ?? []))) scriptFonts.set(s, await discFontFamily(discId, profile, s));
  const fontOf = (script: string): string => scriptFonts.get(script) ?? font;
  const instruction: Record<Exercise["kind"], Parameters<typeof t>[0]> = {
    picture_choice: "exPicture",
    word_choice: "exWordChoice",
    match: "exMatch",
    flashcard: "exFlash",
    speak: "exSpeak",
    listen_choose: "exListen",
    dictation: "exDictation",
    type: "exType",
  };
  const extras = await loadExtras(discId, courseJson);
  /** The act's short meaning (from the disc's extras), as a line to show with the word. */
  const gloss = (act: ActView): HTMLElement[] => {
    const g = glossOf(extras, act);
    return g ? [h("p", { class: "gloss", "data-gloss": "", lang: extras.glossary.locale || undefined, dir: "auto" }, g)] : [];
  };
  const acts = steps.map((st) => st.act);
  const letters = extraLetters(acts);
  const inputProfile = chooseProfile(profile.keyboard, profile.speech_script ?? "");
  const tables = await loadTables(discId, inputProfile);
  let i = 0;
  let correct = 0;
  let challenges = 0;

  const record = (step: Step, verdict: string, rating?: number): Promise<unknown> =>
    mode.kind === "review"
      ? reviewAnswer(disc, step.act.reference, step.lessonKey, step.act.key, verdict, rating)
      : recordAct(disc, step.lessonKey, step.act.key, step.act.reference, verdict);

  const courseText = (text: string, cls: string): HTMLElement =>
    h("p", { class: cls, lang: disc.bcp47, dir: disc.direction, style: `font-family: ${font}` }, text);
  // Ruby (doc 31): the act's own script may take its reading from another script of the course.
  const baseScript = profile.speech_script ?? "";
  const rubySpec = profile.scripts?.[baseScript]?.ruby;
  async function rubyText(act: ActView, cls: string): Promise<{ el: HTMLElement; used?: string }> {
    const reading = rubySpec ? act.texts.find(([s]) => s === rubySpec.aligned_script)?.[1] : undefined;
    if (!rubySpec || !reading || reading === act.text) return { el: courseText(act.text, cls) };
    const segs = await textRuby(act.text, reading, rubySpec.type ?? "");
    const p = h("p", { class: `${cls} has-ruby`, lang: disc.bcp47, dir: disc.direction, style: `font-family: ${font}` });
    for (const sg of segs) p.append(sg.rt ? h("ruby", {}, sg.base, h("rt", { "data-script": rubySpec.aligned_script }, sg.rt)) : document.createTextNode(sg.base));
    return { el: p, used: rubySpec.aligned_script };
  }

  async function media(act: ActView, autoplay: boolean, withImage = true): Promise<HTMLElement[]> {
    const out: HTMLElement[] = [];
    if (act.image && withImage) {
      const url = await mediaUrl(discId, act.image);
      if (url) out.push(h("img", { class: "act-image", src: url, alt: "" }));
    }
    if (act.audio) {
      const url = await mediaUrl(discId, act.audio);
      if (url) {
        const audio = new Audio(url);
        audio.playbackRate = Number(settings.audio_speed) || 1;
        out.push(h("button", { class: "sound", "aria-label": t("play"), onclick: () => { audio.currentTime = 0; void audio.play(); } }, `🔊 ${t("play")}`));
        if (autoplay) void audio.play().catch(() => undefined);
      }
    }
    return out;
  }

  function header(): HTMLElement {
    return h(
      "div",
      { class: "player-head" },
      h("button", { class: "link", onclick: () => go(mode.back) }, `${backArrow()} ${t("back")}`),
      h("progress", { max: String(steps.length), value: String(i) }),
    );
  }

  async function show(): Promise<void> {
    if (i >= steps.length) return finish(disc);
    const step = steps[i];
    const act = step.act;
    const isChallenge = act.usage === "challenge" && act.answers.length > 0;
    const ex = step.ex;
    if (isChallenge && ex?.kind === "speak") return showSpeak(act, step);
    if (isChallenge && ex?.kind === "flashcard") return showFlash(act, step);
    if (isChallenge && ex?.kind === "match" && ex.pairs?.length) return showMatch(act, ex, step);
    if (isChallenge && ex && ex.choices.length) return showChoice(act, ex, step);
    const m = await media(act, true);
    if (!isChallenge) {
      const ipa = act.ipa ? h("details", {}, h("summary", {}, t("showIpa")), h("p", { class: "ipa" }, `/${act.ipa}/`)) : null;
      const rb = await rubyText(act, "act-text");
      mount(
        root,
        header(),
        ...m,
        rb.el,
        ...act.texts
          .filter(([s]) => s !== "" && s !== rb.used)
          .map(([s, v]) => (v !== act.text ? h("p", { class: "meta other-script", lang: disc.bcp47, dir: dirOf(s), "data-script": s, style: `font-family: ${fontOf(s)}` }, v) : null)),
        ...gloss(act),
        ipa,
        h("button", { class: "primary", onclick: () => { i++; void show(); } }, t("next")),
      );
      return;
    }
    // Challenge: needs some prompt; if the disc gives neither image nor sound, show the pronunciation.
    const others = act.texts.filter(([s, v]) => s !== "" && v !== act.text);
    const prompt = m.length
      ? m
      : act.ipa
        ? [h("p", { class: "ipa" }, `/${act.ipa}/`)]
        : others.length
          ? others.map(([s, v]) => h("p", { class: "act-text other-script", lang: disc.bcp47, dir: dirOf(s), "data-script": s, style: `font-family: ${fontOf(s)}` }, v))
          : [courseText("…", "act-text")];
    const input = h("input", {
      class: "answer",
      lang: disc.bcp47,
      dir: disc.direction,
      style: `font-family: ${font}`,
      autocomplete: "off",
      autocapitalize: "off",
      spellcheck: "false",
      "aria-label": t("typeAnswer"),
      placeholder: t("typeAnswer"),
    });
    // Disc keyboard data when present; older discs get letters from the lesson's answers.
    const kb = attachKeyboard(input, inputProfile, tables, font, letters, dirOf(inputProfile?.script ?? profile.speech_script ?? ""), (settings.typing_aids as "auto" | "on" | "off") || "auto");
    const feedback = h("div", { class: "feedback", role: "status" });
    const checkBtn = h("button", { class: "primary", type: "submit" }, t("check"));
    const skipBtn = h("button", { type: "button" }, t("skip"));
    const form = h("form", { class: "challenge" }, input, kb.panel, h("div", { class: "row" }, checkBtn, skipBtn), feedback);
    let answered = false;
    challenges++;
    const advance = h("button", { class: "primary", type: "button", onclick: () => { i++; void show(); } }, t("next"));
    form.addEventListener("submit", async (ev) => {
      ev.preventDefault();
      if (answered) return;
      input.value = kb.finalize();
      const v = checkAnswer(act.answers, input.value, profileJson);
      answered = true;
      await record(step, v.verdict);
      if (v.verdict === "incorrect") {
        feedback.replaceChildren(h("p", { class: "bad" }, t("incorrect")), courseText(act.answers[0], "act-text"), ...gloss(act));
      } else {
        correct++;
        const note = v.verdict === "accepted" && v.folds.length ? h("p", { class: "meta fold-note" }, `${t("ignoring")} ${[...new Set(v.folds.map(foldLabel))].join(", ")}`) : null;
        feedback.replaceChildren(h("p", { class: "good" }, v.verdict === "correct" ? t("correct") : t("accepted")), courseText(v.matched ?? act.text, "act-text"), ...gloss(act), ...(note ? [note] : []));
      }
      checkBtn.remove();
      skipBtn.remove();
      feedback.append(advance);
      advance.focus();
    });
    skipBtn.addEventListener("click", async () => {
      if (answered) return;
      answered = true;
      await record(step, "skipped");
      feedback.replaceChildren(courseText(act.answers[0], "act-text"), ...gloss(act));
      checkBtn.remove();
      skipBtn.remove();
      feedback.append(advance);
    });
    const how = h("p", { class: "meta instruction" }, t(instruction[ex?.kind ?? (act.audio ? "dictation" : "type")]));
    mount(root, header(), how, ...prompt, form);
    input.focus();
  }

  /** Choose one: pictures for a shown word, or written forms for a heard one. */
  async function showChoice(act: ActView, ex: Exercise, step: Step): Promise<void> {
    challenges++;
    const pictures = ex.kind === "picture_choice";
    const prompt = [...(pictures ? [courseText(act.text, "act-text")] : []), ...(await media(act, true, ex.kind === "word_choice"))];
    const feedback = h("div", { class: "feedback", role: "status" });
    const advance = h("button", { class: "primary", type: "button", onclick: () => { i++; void show(); } }, t("next"));
    let answered = false;
    const buttons: HTMLButtonElement[] = [];
    const settle = async (verdict: string): Promise<void> => {
      answered = true;
      await record(step, verdict);
      buttons.forEach((b, n) => {
        b.disabled = true;
        if (ex.choices[n].correct) b.classList.add("right");
      });
      skipBtn.remove();
      if (verdict === "correct") {
        correct++;
        feedback.replaceChildren(h("p", { class: "good" }, t("correct")), ...gloss(act));
      } else if (verdict === "incorrect") {
        feedback.replaceChildren(h("p", { class: "bad" }, t("incorrect")), courseText(act.answers[0], "act-text"), ...gloss(act));
      } else {
        feedback.replaceChildren(courseText(act.answers[0], "act-text"), ...gloss(act));
      }
      feedback.append(advance);
      advance.focus();
    };
    for (const [n, c] of ex.choices.entries()) {
      const face: (HTMLElement | string)[] = [];
      if (pictures && c.image) {
        const url = await mediaUrl(discId, c.image);
        face.push(url ? h("img", { class: "choice-image", src: url, alt: "" }) : String(n + 1));
      } else {
        face.push(h("span", { lang: disc.bcp47, dir: disc.direction, style: `font-family: ${font}` }, c.text));
      }
      const b = h("button", { class: "choice", type: "button", "aria-label": pictures ? String(n + 1) : c.text }, ...face) as HTMLButtonElement;
      b.addEventListener("click", () => {
        if (answered) return;
        if (!c.correct) b.classList.add("wrong");
        void settle(c.correct ? "correct" : "incorrect");
      });
      buttons.push(b);
    }
    const skipBtn = h("button", { type: "button", onclick: () => { if (!answered) void settle("skipped"); } }, t("skip"));
    mount(
      root,
      header(),
      h("p", { class: "meta instruction" }, t(instruction[ex.kind])),
      ...prompt,
      h("div", { class: pictures ? "choices pictures" : "choices" }, ...buttons),
      h("div", { class: "row" }, skipBtn),
      feedback,
    );
  }

  /** Self-rated card (review sessions): look at the picture or listen, recall, reveal, rate 1-4. */
  async function showFlash(act: ActView, step: Step): Promise<void> {
    challenges++;
    const m = await media(act, true);
    const answer = h("div", { class: "flash-answer", hidden: true }, courseText(act.answers[0], "act-text"), ...gloss(act));
    const rates: [string, number, string][] = [
      [t("rateAgain"), 1, "incorrect"],
      [t("rateHard"), 2, "accepted"],
      [t("rateGood"), 3, "correct"],
      [t("rateEasy"), 4, "correct"],
    ];
    const rateRow = h("div", { class: "row", hidden: true });
    for (const [label, rating, verdict] of rates) {
      rateRow.append(
        h("button", { type: "button", class: rating === 3 ? "primary" : "", "data-rating": String(rating), onclick: async () => {
          if (rating >= 3) correct++;
          await record(step, verdict, rating);
          i++;
          void show();
        } }, label),
      );
    }
    const advance = h("button", { class: "primary", type: "button", onclick: () => { i++; void show(); } }, t("next"));
    const skipBtn = h("button", { type: "button", onclick: async () => {
      await record(step, "skipped");
      answer.hidden = false;
      for (const b of [reveal, skipBtn, rateRow]) b.remove();
      answer.after(advance);
    } }, t("skip"));
    const reveal = h("button", { class: "primary", type: "button", onclick: () => { answer.hidden = false; rateRow.hidden = false; reveal.remove(); skipBtn.remove(); } }, t("showAnswer"));
    mount(root, header(), h("p", { class: "meta instruction" }, t("exFlash")), ...m, h("div", { class: "row" }, reveal, skipBtn), answer, rateRow);
  }

  /** Join each word to its picture. Mistakes lower the verdict; the act's result is the verdict. */
  async function showMatch(act: ActView, ex: Exercise, step: Step): Promise<void> {
    challenges++;
    const pairs = ex.pairs ?? [];
    let picked: { kind: "word" | "pic"; n: number; el: HTMLButtonElement } | null = null;
    let mistakes = 0;
    let matched = 0;
    let answered = false;
    const feedback = h("div", { class: "feedback", role: "status" });
    const advance = h("button", { class: "primary", type: "button", onclick: () => { i++; void show(); } }, t("next"));
    const order = pairs.map((_, n) => n);
    const picOrder = [...order].reverse(); // different order from the words
    const wordBtns: HTMLButtonElement[] = [];
    const picBtns: HTMLButtonElement[] = [];
    const settle = async (verdict: string): Promise<void> => {
      answered = true;
      await record(step, verdict);
      if (verdict === "correct" || verdict === "accepted") correct++;
      skipBtn.remove();
      feedback.replaceChildren(h("p", { class: verdict === "incorrect" ? "bad" : "good" }, verdict === "skipped" ? "" : verdict === "incorrect" ? t("incorrect") : t("matchDone")), courseText(act.answers[0], "act-text"), ...gloss(act));
      feedback.append(advance);
      advance.focus();
    };
    const choose = (kind: "word" | "pic", n: number, el: HTMLButtonElement): void => {
      if (answered || el.disabled) return;
      if (!picked || picked.kind === kind) {
        picked?.el.classList.remove("on");
        picked = { kind, n, el };
        el.classList.add("on");
        return;
      }
      const other = picked;
      picked = null;
      other.el.classList.remove("on");
      if (other.n === n) {
        for (const b of [other.el, el]) {
          b.disabled = true;
          b.classList.add("right");
        }
        matched++;
        if (matched === pairs.length) void settle(mistakes === 0 ? "correct" : mistakes <= 2 ? "accepted" : "incorrect");
      } else {
        mistakes++;
        for (const b of [other.el, el]) {
          b.classList.add("wrong");
          setTimeout(() => b.classList.remove("wrong"), 600);
        }
      }
    };
    const wordCol = h("div", { class: "match-col" });
    const picCol = h("div", { class: "match-col" });
    for (const n of order) {
      const b = h("button", { class: "choice", type: "button", "data-n": String(n) }, h("span", { lang: disc.bcp47, dir: disc.direction, style: `font-family: ${font}` }, pairs[n].text)) as HTMLButtonElement;
      b.addEventListener("click", () => choose("word", n, b));
      wordBtns.push(b);
      wordCol.append(b);
    }
    for (const n of picOrder) {
      const url = pairs[n].image ? await mediaUrl(discId, pairs[n].image as string) : undefined;
      const b = h("button", { class: "choice", type: "button", "data-n": String(n), "aria-label": String(n + 1) }, url ? h("img", { class: "choice-image", src: url, alt: "" }) : String(n + 1)) as HTMLButtonElement;
      b.addEventListener("click", () => choose("pic", n, b));
      picBtns.push(b);
      picCol.append(b);
    }
    const skipBtn = h("button", { type: "button", onclick: () => { if (!answered) void settle("skipped"); } }, t("skip"));
    mount(root, header(), h("p", { class: "meta instruction" }, t("exMatch")), h("div", { class: "match" }, wordCol, picCol), h("div", { class: "row" }, skipBtn), feedback);
  }

  /** Say the word: record, compare with the model recording, show a rough label. Never graded. */
  async function showSpeak(act: ActView, step: Step): Promise<void> {
    const m = await media(act, false);
    const feedback = h("div", { class: "feedback", role: "status" });
    const advance = h("button", { class: step ? "primary" : "", type: "button", onclick: () => { i++; void show(); } }, t("next"));
    const recBtn = h("button", { class: "primary", type: "button", id: "record" }, `🎙 ${t("record")}`) as HTMLButtonElement;
    let recording: { stop: () => Promise<{ samples: Float32Array; rate: number }> } | null = null;
    const modelUrl = act.audio ? await mediaUrl(discId, act.audio) : undefined;
    recBtn.addEventListener("click", async () => {
      if (recording) {
        const r = recording;
        recording = null;
        recBtn.disabled = true;
        recBtn.textContent = "…";
        try {
          const attempt = await r.stop();
          const model = await decodeUrl(modelUrl as string);
          const sc = speechScore(model.samples, model.rate, attempt.samples, attempt.rate);
          const label = sc.label === "close" ? t("scoreClose") : sc.label === "far" ? t("scoreFar") : t("scoreUncertain");
          await recordSpeak(disc, step.lessonKey, act.key, act.reference, sc.label === "close");
          feedback.replaceChildren(h("p", { class: sc.label === "close" ? "good" : "meta", "data-label": sc.label }, label), h("p", { class: "hint" }, t("speakNote")));
        } catch (e) {
          feedback.replaceChildren(h("p", { class: "bad" }, `${t("micDenied")} ${String(e instanceof Error ? e.message : e)}`));
        }
        recBtn.disabled = false;
        recBtn.textContent = `🎙 ${t("tryAgain")}`;
        return;
      }
      try {
        recording = await startRecording();
        recBtn.textContent = `⏹ ${t("stopRecording")}`;
        feedback.replaceChildren();
      } catch (e) {
        feedback.replaceChildren(h("p", { class: "bad" }, `${t("micDenied")} ${String(e instanceof Error ? e.message : e)}`));
      }
    });
    mount(root, header(), h("p", { class: "meta instruction" }, t("exSpeak")), courseText(act.text, "act-text"), ...gloss(act), ...m, h("div", { class: "row" }, recBtn, advance), feedback);
  }

  async function finish(d: Disc): Promise<void> {
    if (mode.kind === "lesson") await completeLesson(d, lessonKey, mode.since);
    const nextKey = mode.kind === "lesson" ? (await flowFor(d, courseJson)).next : null;
    mount(
      root,
      h("h2", {}, mode.kind === "review" ? t("reviewDone") : t("finished")),
      challenges ? h("p", { class: "score" }, `${correct}/${challenges} ${t("score")}`) : null,
      h(
        "div",
        { class: "row" },
        h("button", { class: "primary", onclick: () => go(mode.back) }, t("done")),
        nextKey && nextKey !== lessonKey ? h("button", { onclick: () => go(`play/${encodeURIComponent(discId)}/${encodeURIComponent(nextKey)}`) }, t("nextLesson")) : null,
        mode.kind === "lesson" ? h("button", { onclick: () => void playerView(root, discId, lessonKey) }, t("again")) : null,
      ),
    );
  }

  await show();
}
