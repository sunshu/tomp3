import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWebview } from "@tauri-apps/api/webview";
import { open } from "@tauri-apps/plugin-dialog";
import { revealItemInDir } from "@tauri-apps/plugin-opener";

type Status = "probing" | "ready" | "queued" | "running" | "done" | "skipped" | "failed" | "cancelled";

interface AudioStream {
  codec: string;
  language: string | null;
  detail: string;
}

interface ProbeInfo {
  duration: number | null;
  audioStreams: AudioStream[];
}

interface Item {
  id: number;
  path: string;
  name: string;
  status: Status;
  percent: number;
  duration: number | null;
  streams: AudioStream[];
  track: number;
  message: string;
  output: string;
  row?: HTMLLIElement;
}

interface Settings {
  outMode: "same" | "custom";
  outDir: string;
  quality: string;
  conflict: "skip" | "rename" | "overwrite";
  parallel: number;
}

const VIDEO_EXTS = [
  "mp4", "m4v", "mkv", "webm", "mov", "avi", "flv", "f4v", "wmv", "asf", "ts", "m2ts", "mts",
  "mpg", "mpeg", "vob", "3gp", "3g2", "rm", "rmvb", "ogv", "mxf", "dv", "wtv",
];

const $ = <T extends HTMLElement>(id: string) => document.getElementById(id) as T;

const els = {
  add: $<HTMLButtonElement>("add-btn"),
  start: $<HTMLButtonElement>("start-btn"),
  stop: $<HTMLButtonElement>("stop-btn"),
  clear: $<HTMLButtonElement>("clear-btn"),
  clearDone: $<HTMLButtonElement>("clear-done-btn"),
  outMode: $<HTMLSelectElement>("out-mode"),
  outDirWrap: $<HTMLSpanElement>("out-dir-wrap"),
  outDir: $<HTMLSpanElement>("out-dir"),
  pickDir: $<HTMLButtonElement>("pick-dir-btn"),
  quality: $<HTMLSelectElement>("quality"),
  conflict: $<HTMLSelectElement>("conflict"),
  parallel: $<HTMLSelectElement>("parallel"),
  ctxMenu: $<HTMLInputElement>("ctx-menu"),
  ctxWrap: $<HTMLLabelElement>("ctx-wrap"),
  list: $<HTMLUListElement>("list"),
  empty: $<HTMLDivElement>("empty"),
  summary: $<HTMLSpanElement>("summary"),
  ffmpegInfo: $<HTMLSpanElement>("ffmpeg-info"),
  overlay: $<HTMLDivElement>("drop-overlay"),
};

const SETTINGS_KEY = "tomp3.settings";
const defaults: Settings = { outMode: "same", outDir: "", quality: "v2", conflict: "skip", parallel: 2 };
let settings: Settings = { ...defaults, ...JSON.parse(localStorage.getItem(SETTINGS_KEY) ?? "{}") };

const items: Item[] = [];
let nextId = 1;
let running = false;

function saveSettings() {
  localStorage.setItem(SETTINGS_KEY, JSON.stringify(settings));
}

function baseName(p: string) {
  return p.split(/[\\/]/).pop() ?? p;
}

function fmtDuration(sec: number | null) {
  if (sec == null) return "";
  const s = Math.round(sec);
  const h = Math.floor(s / 3600);
  const m = Math.floor((s % 3600) / 60);
  const r = String(s % 60).padStart(2, "0");
  return h ? `${h}:${String(m).padStart(2, "0")}:${r}` : `${m}:${r}`;
}

function friendlyError(msg: string) {
  if (/matches no streams|option 'map'/.test(msg)) return "没有找到音轨（这个视频可能没有声音）";
  if (/Invalid data found/.test(msg)) return "无法识别的文件格式，或文件已损坏";
  if (/does not contain any stream/.test(msg)) return "没有找到音轨";
  if (/Permission denied/.test(msg)) return "没有写入权限";
  if (/Decoder .* not found|Unsupported codec|not supported/i.test(msg)) return "不支持这个音频编码";
  return msg;
}

const STATUS_TEXT: Record<Status, string> = {
  probing: "读取中…",
  ready: "等待开始",
  queued: "排队中",
  running: "转换中",
  done: "完成",
  skipped: "已跳过（同名文件已存在）",
  failed: "失败",
  cancelled: "已取消",
};

// ---------- rendering ----------

function renderItem(item: Item) {
  if (!item.row) {
    item.row = document.createElement("li");
    els.list.appendChild(item.row);
  }
  const row = item.row;
  row.className = `item ${item.status}`;
  row.innerHTML = "";

  const info = document.createElement("div");
  info.className = "info";
  const name = document.createElement("div");
  name.className = "name";
  name.textContent = item.name;
  name.title = item.path;
  const meta = document.createElement("div");
  meta.className = "meta";
  const parts: string[] = [];
  if (item.duration != null) parts.push(fmtDuration(item.duration));
  const s = item.streams[item.track];
  if (s) parts.push([s.codec, s.detail].filter(Boolean).join(" · "));
  meta.textContent = parts.join("　");
  info.append(name, meta);

  if (item.streams.length > 1) {
    const sel = document.createElement("select");
    sel.className = "track";
    item.streams.forEach((st, i) => {
      const o = document.createElement("option");
      o.value = String(i);
      o.textContent = `音轨 ${i + 1}${st.language ? ` (${st.language})` : ""} ${st.codec}`;
      sel.appendChild(o);
    });
    sel.value = String(item.track);
    sel.disabled = !["ready", "failed", "cancelled", "skipped", "done"].includes(item.status);
    sel.onchange = () => {
      item.track = Number(sel.value);
      renderItem(item);
    };
    info.appendChild(sel);
  }

  const state = document.createElement("div");
  state.className = "state";
  const label = document.createElement("div");
  label.className = "label";
  label.textContent =
    item.status === "running" ? `${STATUS_TEXT.running} ${item.percent.toFixed(0)}%` : STATUS_TEXT[item.status];
  state.appendChild(label);
  if (item.message) {
    const msg = document.createElement("div");
    msg.className = "msg";
    msg.textContent = item.message;
    msg.title = item.message;
    state.appendChild(msg);
  }
  const bar = document.createElement("div");
  bar.className = "bar";
  const fill = document.createElement("div");
  fill.style.width = `${item.status === "done" ? 100 : item.percent}%`;
  bar.appendChild(fill);
  state.appendChild(bar);

  const actions = document.createElement("div");
  actions.className = "actions";
  if (item.status === "running" || item.status === "queued") {
    actions.appendChild(button("取消", () => cancelItem(item)));
  }
  if ((item.status === "done" || item.status === "skipped") && item.output) {
    actions.appendChild(button("打开位置", () => revealItemInDir(item.output).catch(() => {})));
  }
  if (item.status !== "running" && item.status !== "queued") {
    actions.appendChild(button("移除", () => removeItem(item), "ghost"));
  }

  row.append(info, state, actions);
}

function button(text: string, onClick: () => void, cls = "") {
  const b = document.createElement("button");
  b.textContent = text;
  if (cls) b.className = cls;
  b.onclick = onClick;
  return b;
}

function renderChrome() {
  els.empty.hidden = items.length > 0;
  const count = (s: Status) => items.filter((i) => i.status === s).length;
  const startable = items.some((i) => ["ready", "failed", "cancelled"].includes(i.status));
  els.start.disabled = running || !startable;
  els.stop.hidden = !running;
  els.add.disabled = false;
  els.clear.disabled = running || items.length === 0;
  els.clearDone.disabled = !items.some((i) => i.status === "done" || i.status === "skipped");
  const parts = [`共 ${items.length} 个`];
  if (count("done")) parts.push(`完成 ${count("done")}`);
  if (count("skipped")) parts.push(`跳过 ${count("skipped")}`);
  if (count("failed")) parts.push(`失败 ${count("failed")}`);
  if (count("running") || count("queued")) parts.push(`进行中 ${count("running") + count("queued")}`);
  els.summary.textContent = items.length ? parts.join("，") : "";
}

function applySettingsToUi() {
  els.outMode.value = settings.outMode;
  els.outDirWrap.hidden = settings.outMode !== "custom";
  els.outDir.textContent = settings.outDir || "未选择";
  els.outDir.title = settings.outDir;
  els.quality.value = settings.quality;
  els.conflict.value = settings.conflict;
  els.parallel.value = String(settings.parallel);
}

// ---------- list management ----------

async function addPaths(paths: string[]) {
  const known = new Set(items.map((i) => i.path.toLowerCase()));
  const fresh: Item[] = [];
  for (const path of paths) {
    if (known.has(path.toLowerCase())) continue;
    known.add(path.toLowerCase());
    const item: Item = {
      id: nextId++,
      path,
      name: baseName(path),
      status: "probing",
      percent: 0,
      duration: null,
      streams: [],
      track: 0,
      message: "",
      output: "",
    };
    items.push(item);
    fresh.push(item);
    renderItem(item);
  }
  renderChrome();
  await runPool(fresh, 4, probeItem);
}

async function probeItem(item: Item) {
  try {
    const info = await invoke<ProbeInfo>("probe", { path: item.path });
    item.duration = info.duration;
    item.streams = info.audioStreams;
    if (info.audioStreams.length === 0) {
      item.status = "failed";
      item.message = "没有找到音轨（这个视频可能没有声音）";
    } else {
      item.status = "ready";
    }
  } catch (e) {
    item.status = "failed";
    item.message = friendlyError(String(e));
  }
  if (item.row) {
    renderItem(item);
    renderChrome();
  }
}

function removeItem(item: Item) {
  const i = items.indexOf(item);
  if (i >= 0) items.splice(i, 1);
  item.row?.remove();
  item.row = undefined;
  renderChrome();
}

function cancelItem(item: Item) {
  if (item.status === "queued") {
    item.status = "cancelled";
    renderItem(item);
    renderChrome();
  } else if (item.status === "running") {
    invoke("cancel", { id: item.id });
  }
}

async function runPool<T>(list: T[], size: number, worker: (t: T) => Promise<void>) {
  let index = 0;
  const lanes = Array.from({ length: Math.min(size, list.length) }, async () => {
    while (index < list.length) {
      await worker(list[index++]);
    }
  });
  await Promise.all(lanes);
}

// ---------- conversion ----------

async function convertItem(item: Item) {
  if (item.status !== "queued") return;
  item.status = "running";
  item.percent = 0;
  item.message = "";
  renderItem(item);
  renderChrome();
  try {
    const res = await invoke<{ status: "done" | "skipped" | "cancelled"; output: string }>("convert", {
      job: {
        id: item.id,
        input: item.path,
        outputDir: settings.outMode === "custom" ? settings.outDir : null,
        conflict: settings.conflict,
        quality: settings.quality,
        track: item.track,
        duration: item.duration,
      },
    });
    item.status = res.status;
    item.output = res.output;
    if (res.status === "done" || res.status === "skipped") item.message = res.output;
  } catch (e) {
    item.status = "failed";
    item.message = friendlyError(String(e));
  }
  if (item.row) {
    renderItem(item);
    renderChrome();
  }
}

async function startAll() {
  if (running) return;
  if (settings.outMode === "custom" && !settings.outDir) {
    await pickDir();
    if (!settings.outDir) return;
  }
  const batch = items.filter((i) => ["ready", "failed", "cancelled"].includes(i.status) && i.streams.length > 0);
  if (batch.length === 0) return;
  for (const i of batch) {
    i.status = "queued";
    i.percent = 0;
    i.message = "";
    renderItem(i);
  }
  running = true;
  renderChrome();
  await runPool(batch, settings.parallel, convertItem);
  running = false;
  renderChrome();
}

async function stopAll() {
  for (const i of items) {
    if (i.status === "queued") {
      i.status = "cancelled";
      renderItem(i);
    }
  }
  await invoke("cancel_all");
  renderChrome();
}

async function pickFiles() {
  const picked = await open({
    multiple: true,
    title: "选择视频文件",
    filters: [
      { name: "视频文件", extensions: VIDEO_EXTS },
      { name: "所有文件", extensions: ["*"] },
    ],
  });
  if (picked) await addPaths(Array.isArray(picked) ? picked : [picked]);
}

async function pickDir() {
  const dir = await open({ directory: true, title: "选择输出目录", defaultPath: settings.outDir || undefined });
  if (typeof dir === "string") {
    settings.outDir = dir;
    saveSettings();
    applySettingsToUi();
  }
}

// ---------- wiring ----------

function wire() {
  els.add.onclick = pickFiles;
  els.start.onclick = startAll;
  els.stop.onclick = stopAll;
  els.pickDir.onclick = pickDir;
  els.clear.onclick = () => {
    for (const i of [...items]) removeItem(i);
  };
  els.clearDone.onclick = () => {
    for (const i of items.filter((x) => x.status === "done" || x.status === "skipped")) removeItem(i);
  };
  els.outMode.onchange = () => {
    settings.outMode = els.outMode.value as Settings["outMode"];
    saveSettings();
    applySettingsToUi();
    if (settings.outMode === "custom" && !settings.outDir) pickDir();
  };
  els.quality.onchange = () => {
    settings.quality = els.quality.value;
    saveSettings();
  };
  els.conflict.onchange = () => {
    settings.conflict = els.conflict.value as Settings["conflict"];
    saveSettings();
  };
  els.parallel.onchange = () => {
    settings.parallel = Number(els.parallel.value);
    saveSettings();
  };

  listen<{ id: number; percent: number }>("convert-progress", ({ payload }) => {
    const item = items.find((i) => i.id === payload.id);
    if (item && item.status === "running") {
      item.percent = payload.percent;
      const fill = item.row?.querySelector<HTMLDivElement>(".bar > div");
      const label = item.row?.querySelector<HTMLDivElement>(".label");
      if (fill) fill.style.width = `${payload.percent}%`;
      if (label) label.textContent = `${STATUS_TEXT.running} ${payload.percent.toFixed(0)}%`;
    }
  });

  els.ctxMenu.onchange = async () => {
    const want = els.ctxMenu.checked;
    els.ctxMenu.disabled = true;
    try {
      els.ctxMenu.checked = await invoke<boolean>("context_menu_set", { enabled: want });
      showNotice(want ? "已添加到右键菜单" + (isWindows ? "（Windows 11 在“显示更多选项”里）" : "") : "已从右键菜单移除");
    } catch (e) {
      els.ctxMenu.checked = !want;
      showNotice(String(e), true);
    } finally {
      els.ctxMenu.disabled = false;
    }
  };

  listen("files-pending", () => pullPendingFiles());

  getCurrentWebview().onDragDropEvent((event) => {
    const p = event.payload;
    if (p.type === "enter" || p.type === "over") {
      els.overlay.hidden = false;
    } else if (p.type === "drop") {
      els.overlay.hidden = true;
      addPaths(p.paths);
    } else {
      els.overlay.hidden = true;
    }
  });
}

const isWindows = navigator.userAgent.includes("Windows");
let noticeTimer: number | undefined;

function showNotice(text: string, isError = false) {
  els.summary.textContent = text;
  els.summary.classList.toggle("error", isError);
  clearTimeout(noticeTimer);
  noticeTimer = window.setTimeout(() => {
    els.summary.classList.remove("error");
    renderChrome();
  }, 4000);
}

async function pullPendingFiles() {
  const files = await invoke<string[]>("take_pending_files");
  if (files.length) await addPaths(files);
}

async function init() {
  applySettingsToUi();
  wire();
  renderChrome();
  invoke<string>("ffmpeg_version")
    .then((v) => {
      els.ffmpegInfo.textContent = "ffmpeg " + (v.match(/ffmpeg version (\S+)/)?.[1] ?? "");
      els.ffmpegInfo.title = v;
    })
    .catch((e) => {
      els.ffmpegInfo.textContent = "找不到 ffmpeg";
      els.ffmpegInfo.title = String(e);
      els.ffmpegInfo.classList.add("error");
    });
  invoke<boolean>("context_menu_status")
    .then((on) => (els.ctxMenu.checked = on))
    .catch(() => (els.ctxWrap.hidden = true));
  await pullPendingFiles();
}

init();
