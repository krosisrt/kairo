/**
 * Recording a macro (SKEIN-30, docs/next/snippets.md "The plan: recording"): what the user types
 * in one tab, turned into steps. Kept in memory only; a file is written only when the user saves
 * the draft in Settings › Library (D7: keystrokes never reach the logs).
 *
 * - A line becomes a step at Enter: the cursor's line as the screen shows it, minus the prompt
 *   (the text left of the cursor when the line's first key was typed), so Tab completion,
 *   history and paste give what ran (choice 4a). An alias is kept as its expansion.
 * - Before each line but the first, a `wait_for` on the prompt seen before it, escaped.
 * - Ctrl+C, Ctrl+D and Esc on an empty line are steps of their own.
 * - A line typed with echo off is never kept: when the screen does not show what was typed, or
 *   the line answers a login question (password, passphrase, host key), an `{{ask:Password}}`
 *   step takes its place (choice 3b) and `leftOut` counts it.
 * - A paste that holds Enter: each whole line is a step (the first after what was typed before
 *   it); a part after the last Enter is not kept. At a login question it is left out too, and so
 *   is a line that the screen has not shown by the end (`finish`): a question Kairo does not know
 *   ("Token:") reads it with echo off.
 * - Full-screen programs are not recorded (`paused`).
 */
import { plain, type Step } from './macros';

export interface KeyContext {
  /** The screen's text left of the cursor (its logical line). */
  screenBefore: string;
  /** A full-screen program has the screen. */
  fullscreen: boolean;
  /** The last output line is a login question (`atLoginPrompt`). */
  loginPrompt: boolean;
  /** What Skein sent for this key: the alias expander may have replaced it. */
  sent: string;
  /** What Skein's line copy says was typed, when it is sure (`LineTracker`, clean); else null. */
  typed: string | null;
}

/** Waits this long for each prompt on replay. */
export const PROMPT_TIMEOUT_S = 10;
/** The step in place of a line typed with echo off. */
export const ASK_STEP = '{{ask:Password}}\r';

const LONE: Record<string, true> = { '\x03': true, '\x04': true, '\x1b': true };

/** `text` as a regular expression that matches it literally. */
export function escapeRegex(text: string): string {
  return text.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');
}

/** Text without its spaces: a shell wraps a long line with its own. */
const squash = (text: string) => text.replace(/\s+/g, '');
/** Output looked through for the echo of what was pasted. */
const HEARD_MAX = 65536;

export class Recorder {
  steps: Step[] = [];
  /** Lines typed with echo off, kept as an {{ask:…}} instead. */
  leftOut = 0;
  /** A full-screen program had the screen at the last key. */
  paused = false;
  /** Lines recorded (sends, the lone keys included). */
  lines = 0;

  private started = false;
  private prompt = '';
  private loginAtStart = false;
  private keys = 0;
  /** Pasted lines whose echo has not been seen yet. The first of a paste is echoed where the cursor is, so before
   *  any new line (`here`: the output until then): the same words further down are a program's, such as a token it
   *  read unseen and prints. */
  private unseen: { step: { send: string }; text: string; here?: string }[] = [];
  private heard = '';

  /** A key (or a paste) from the user in this tab, before it is sent. */
  key(data: string, ctx: KeyContext) {
    this.paused = ctx.fullscreen;
    if (ctx.fullscreen) return;
    const enter = data.includes('\r');
    if (enter && data.length > 1 && !/^\x15[^\r]*\r$/.test(ctx.sent)) {
      this.paste(data, ctx);
      return;
    }
    if (!this.started && LONE[data]) {
      this.add(data, null);
      return;
    }
    if (data === '\x03') {
      // Ctrl+C on a line typed so far: the shell drops the line; so does the recording.
      this.started = false;
      return;
    }
    if (!this.started && !enter) {
      this.started = true;
      this.prompt = ctx.screenBefore;
      this.loginAtStart = ctx.loginPrompt;
      this.keys = 0;
    }
    if (!enter) {
      this.keys += 1;
      return;
    }
    this.enter(ctx);
  }

  private enter(ctx: KeyContext) {
    const prompt = this.started ? this.prompt : ctx.screenBefore;
    const login = ctx.loginPrompt || (this.started && this.loginAtStart);
    const typedKeys = this.started ? this.keys : 0;
    this.started = false;
    // An alias at Enter: Ctrl+U, its expansion, Enter (aliasInput).
    const alias = /^\x15([^\r]*)\r$/.exec(ctx.sent);
    const shown = ctx.screenBefore.startsWith(prompt) ? ctx.screenBefore.slice(prompt.length) : ctx.screenBefore;
    let echoed = shown.trim() !== '' || typedKeys === 0;
    if (ctx.typed !== null && ctx.typed.trim() && !ctx.screenBefore.trimEnd().endsWith(ctx.typed.trimEnd())) echoed = false;
    if (login || !echoed) {
      this.leftOut += 1;
      this.add(ASK_STEP, prompt);
      return;
    }
    const command = alias ? alias[1] : shown.trim();
    this.add(`${command}\r`, prompt);
  }

  /** A paste with Enter in it (bracketed-paste marks removed). */
  private paste(data: string, ctx: KeyContext) {
    const prompt = this.started ? this.prompt : ctx.screenBefore;
    const login = ctx.loginPrompt || (this.started && this.loginAtStart);
    const before = ctx.screenBefore.startsWith(prompt) ? ctx.screenBefore.slice(prompt.length) : '';
    const lines = data.replace(/\x1b\[20[01]~/g, '').split(/\r\n?|\n/);
    lines.pop(); // after the last Enter: not run yet
    this.started = false;
    lines.forEach((l, i) => {
      if (login && i === 0) {
        this.leftOut += 1;
        this.add(ASK_STEP, prompt);
      } else {
        const step = this.add(`${i === 0 ? before + l : l}\r`, i === 0 ? prompt : null);
        const text = squash(l);
        if (!text) return;
        if (!this.unseen.length) this.heard = '';
        this.unseen.push({ step, text, here: i === 0 ? '' : undefined });
      }
    });
  }

  /** The session's output: a pasted line that shows in it, after the ones before it, was echoed. */
  output(text: string) {
    if (!this.unseen.length) return;
    this.heard = (this.heard + text).slice(-HEARD_MAX);
    const shown = squash(plain(this.heard));
    let from = 0;
    this.unseen = this.unseen.filter((u) => {
      if (u.here !== undefined) {
        if (!u.here.includes('\n')) u.here = (u.here + text).slice(0, HEARD_MAX);
        if (!squash(plain(u.here.split('\n', 1)[0])).includes(u.text)) return true;
      }
      const at = shown.indexOf(u.text, from);
      if (at >= 0) from = at + u.text.length;
      return at < 0;
    });
  }

  /** The end: the steps, without the pasted lines that were never shown. */
  finish(): Step[] {
    for (const u of this.unseen) {
      u.step.send = ASK_STEP;
      this.leftOut += 1;
    }
    this.unseen = [];
    return this.steps;
  }

  private add(send: string, prompt: string | null) {
    const p = prompt?.trim();
    if (this.lines > 0 && p) this.steps.push({ wait_for: escapeRegex(p), timeout_s: PROMPT_TIMEOUT_S });
    const step = { send };
    this.steps.push(step);
    this.lines += 1;
    return step;
  }
}

/** A recorded macro's name: "recorded 14:02". */
export function recordedName(now = new Date()): string {
  const p = (n: number) => String(n).padStart(2, '0');
  return `recorded ${p(now.getHours())}:${p(now.getMinutes())}`;
}
