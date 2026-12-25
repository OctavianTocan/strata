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

/// Shows what the camera sees until `read` has taken a code, which it is given as grey pictures, or the person closes it.
export async function scan(read) {
  const sheet = document.body.appendChild(document.createElement("dialog"));
  sheet.style = "outline:0;box-sizing:border-box;width:min(100vw - 32px,420px);border:0;border-radius:36px;padding:16px;background:inherit;color:inherit;font:16px/24px system-ui;text-align:center";
  const video = sheet.appendChild(document.createElement("video"));
  video.style = "display:block;width:100%;aspect-ratio:1;object-fit:cover;border-radius:20px;background:#0003";
  video.muted = video.playsInline = true;
  const words = sheet.appendChild(document.createElement("p"));
  words.style = "margin:16px 8px";
  words.setAttribute("aria-live", "polite");
  words.textContent = "Point the camera at the code on the computer";
  const close = sheet.appendChild(document.createElement("button"));
  close.style = "width:100%;height:48px;border:0;border-radius:24px;background:color-mix(in srgb,currentColor 10%,transparent);color:inherit;font:500 15px system-ui";
  close.textContent = "Close";
  close.onclick = () => sheet.close();
  let stream;
  sheet.onclose = () => {
    stream?.getTracks().forEach((track) => track.stop());
    sheet.remove();
  };
  // Not the button, which would show a ring at once.
  sheet.tabIndex = -1;
  sheet.autofocus = true;
  sheet.showModal();
  try {
    if (!navigator.mediaDevices) throw new DOMException("", "NotFoundError");
    stream = await navigator.mediaDevices.getUserMedia({ audio: false, video: { facingMode: "environment", width: { ideal: 1280 } } });
    // Closed while the browser was asking.
    if (!sheet.open) return stream.getTracks().forEach((track) => track.stop());
    video.srcObject = stream;
    await video.play();
  } catch (error) {
    if (!sheet.open) return;
    video.remove();
    words.textContent = error.name === "NotAllowedError"
      ? "This page may not use the camera. Allow it in your browser, or paste the address instead."
      : "No camera can be used here. Paste the address instead.";
    return;
  }
  const paper = new OffscreenCanvas(1, 1);
  const pen = paper.getContext("2d", { willReadFrequently: true });
  while (sheet.open) {
    const size = Math.min(1, 960 / Math.max(video.videoWidth, video.videoHeight, 1));
    paper.width = Math.max(1, video.videoWidth * size);
    paper.height = Math.max(1, video.videoHeight * size);
    pen.drawImage(video, 0, 0, paper.width, paper.height);
    const { data } = pen.getImageData(0, 0, paper.width, paper.height);
    const grey = new Uint8Array(data.length / 4);
    for (let i = 0; i < grey.length; i++) grey[i] = (data[i * 4] * 77 + data[i * 4 + 1] * 151 + data[i * 4 + 2] * 28) >> 8;
    if (read(grey, paper.width)) sheet.close();
    await new Promise((next) => setTimeout(next, 120));
  }
}
