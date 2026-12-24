// What the app needs from the browser: one file in the storage that only this page can read, a name, and how the person counts hours and weeks.

const file = "strata.db";
let mine = false;

/// The record as this page last kept it, or nothing the first time. The newest page takes over from an older one, because two would write over each other.
export async function kept() {
  mine = true;
  navigator.locks.request("strata", { steal: true }, () => new Promise(() => {})).catch(() => {
    mine = false;
    const note = document.body.appendChild(document.createElement("button"));
    note.textContent = "Strata is open in another tab. Use it here instead";
    note.style = "position:fixed;inset:0;width:100%;border:0;font:500 16px system-ui;background:inherit;color:inherit";
    note.onclick = () => location.reload();
  });
  const folder = await navigator.storage.getDirectory();
  try {
    return new Uint8Array(await (await (await folder.getFileHandle(file)).getFile()).arrayBuffer());
  } catch (error) {
    if (error.name === "NotFoundError") return undefined;
    throw error;
  }
}

/// Replaces the record in one go: a page that closes halfway leaves the old one as it was.
export async function keep(record) {
  if (!mine) return;
  const folder = await navigator.storage.getDirectory();
  const writer = await (await folder.getFileHandle(file, { create: true })).createWritable();
  await writer.write(record);
  await writer.close();
}

/// How a computer lists this page among its phones, such as "Chrome on Linux".
export function name() {
  const about = navigator.userAgent;
  const browser = [["Edg/", "Edge"], ["Firefox/", "Firefox"], ["Chrome/", "Chrome"], ["Safari/", "Safari"]].find(([mark]) => about.includes(mark));
  const system = [["Android", "Android"], ["iPhone", "iPhone"], ["Mac", "Mac"], ["Windows", "Windows"], ["Linux", "Linux"]].find(([mark]) => about.includes(mark));
  return [browser?.[1] ?? "Browser", system?.[1]].filter(Boolean).join(" on ");
}

/// Whether the browser has to paint without a graphics card.
export async function plain() {
  return !(await navigator.gpu?.requestAdapter().catch(() => null));
}

/// Leaves a word in the console when something goes wrong.
export function say(text) {
  console.warn(text);
}

/// Whether the person counts the hours to 24.
export function full() {
  return new Intl.DateTimeFormat(undefined, { hour: "numeric" }).resolvedOptions().hourCycle?.startsWith("h2") ?? true;
}

/// The day the person's week starts with, from 0 for Monday.
export function week() {
  const place = new Intl.Locale(navigator.language);
  return ((place.getWeekInfo?.() ?? place.weekInfo)?.firstDay ?? 1) - 1;
}
