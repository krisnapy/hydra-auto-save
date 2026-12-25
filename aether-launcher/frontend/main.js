const button = document.querySelector("#scan");
const feedback = document.querySelector("#feedback");
const results = document.querySelector("#results");

function element(tag, text, className) {
  const node = document.createElement(tag);
  node.textContent = text;
  if (className) node.className = className;
  return node;
}

const messages = {
  waiting_for_save: ["Menunggu save pertama", "Buka game, buat save, lalu periksa ulang."],
  unknown: ["Lokasi save belum ditemukan", "Jika game baru dipasang, buat save pertama lalu periksa ulang."],
  error: ["Folder gagal diperiksa", ""],
};

const controls = new Map();
let timer;
function track(id, state) {
  controls.get(id)?.(state);
  if (state.running && !timer) timer = setTimeout(refreshSessions, 2000);
}

async function refreshSessions() {
  clearTimeout(timer);
  timer = null;
  try {
    const sessions = await window.__TAURI__.core.invoke("sessions");
    for (const [id, state] of Object.entries(sessions)) track(id, state);
  } catch (error) {
    feedback.textContent = "Status game tidak tersedia. " + String(error);
  }
}

function launchControls(card, heading, { id, choices, needs_runner, unavailable = [] }, installation) {
  const status = element("p", "", "play-state");
  status.setAttribute("role", "status");
  if (!choices.length) {
    status.textContent = needs_runner
      ? "Pasang umu-launcher atau Wine, lalu periksa ulang. UMU dapat mengunduh Proton saat pertama digunakan."
      : "File game belum ditemukan. Periksa isi folder dan akses partisi.";
    for (const file of unavailable) card.append(element("code", file, "play-path"));
    card.append(status);
    return;
  }
  const play = element("button", "▶  Mainkan", "play");
  heading.append(play);
  const pref = "launch:" + id;
  const saved = localStorage.getItem(pref);
  const previous = choices.find(c => c.key === saved) ?? choices[0];
  const options = element("div", "", "play-options");
  const path = element("code", "", "play-path");
  const note = element("p", "");
  function field(label) {
    const wrapper = element("label", label);
    const input = document.createElement("select");
    input.setAttribute("aria-label", label);
    wrapper.append(input);
    options.append(wrapper);
    return input;
  }
  function option(label, value) {
    const node = element("option", label);
    node.value = value;
    return node;
  }
  const files = field("Executable");
  const select = field("Runner");
  const unique = new Map(choices.map(c => [c.executable, c.bytes]));
  for (const [file, bytes] of unique) {
    const size = bytes >= 1048576
      ? (bytes / 1048576).toFixed(1) + " MiB"
      : (bytes / 1024).toFixed(1) + " KiB";
    const hint = file === choices[0].executable ? "Disarankan · " : "";
    files.append(option(hint + file + (bytes ? " · " + size : ""), file));
  }
  const manual = document.createElement("input");
  manual.type = "text";
  manual.placeholder = "Path lengkap atau relatif terhadap folder game";
  manual.setAttribute("aria-label", "Path executable manual");
  manual.spellcheck = false;
  manual.autocomplete = "off";
  const custom = "manual:" + id;
  const isManual = () => files.value === ":manual:";
  if (previous.executable) files.append(option("Masukkan path manual…", ":manual:"));
  manual.value = localStorage.getItem(custom) || "";
  files.value = previous.executable && saved === previous.key && manual.value ? ":manual:" : previous.executable;
  options.hidden = !previous.executable;
  const support = document.createElement("details");
  const prefix = element("code", "", "play-path");
  const explain = element("p", "");
  const install = element("button", "Pasang Visual C++ (vcrun2022)", "runtime");
  support.append(element("summary", "Prefix dan komponen Windows"), prefix, explain, install);
  const selected = () => choices.find(c => c.key === select.value);
  function describe() {
    const current = selected();
    support.hidden = !current.prefix;
    prefix.textContent = current.prefix || "";
    install.hidden = !current.runtime;
    explain.textContent = current.runtime
      ? "Tutup game terlebih dahulu. Winetricks akan mengunduh dan memasang runtime Visual C++ di prefix ini."
      : "Runner ini tidak menyediakan Winetricks melalui Aether. Gunakan Wine atau UMU dengan GE-Proton atau UMU-Proton. Beralih keluarga runner dapat mengubah prefix.";
    manual.hidden = !isManual();
    const value = manual.value.trim();
    path.textContent = !isManual() ? current.path
      : !value ? "Masukkan path file di dalam folder game."
      : value.startsWith("/") ? value : installation + "/" + value;
    note.textContent = current.runner === "UMU · Proton otomatis"
      ? "UMU dapat mengunduh Proton saat pertama digunakan." : "";
  }
  function showRunners(preferred) {
    const available = isManual()
      ? [...new Map(choices.map(c => [c.runner, c])).values()]
      : choices.filter(c => c.executable === files.value);
    select.replaceChildren(...available.map(c => option(c.runner, c.key)));
    select.value = (available.find(c => c.key === preferred.key)
      ?? available.find(c => c.runner === preferred.runner) ?? available[0]).key;
    describe();
  }
  function remember() {
    localStorage.setItem(pref, select.value);
    localStorage.setItem(custom, isManual() ? manual.value.trim() : "");
    status.textContent = "";
    describe();
  }
  files.onchange = () => {
    if (isManual() && !manual.value) manual.value = selected().path;
    showRunners(selected());
    remember();
    if (isManual()) manual.focus();
  };
  manual.oninput = remember;
  select.onchange = remember;
  showRunners(previous);
  card.append(options, manual, path, note, support, status);
  function busy(running) {
    play.disabled = manual.disabled = files.disabled = select.disabled = install.disabled = running;
  }
  install.onclick = async () => {
    busy(true);
    status.textContent = "Menyiapkan Winetricks…";
    try {
      track(id, await window.__TAURI__.core.invoke("install_vcredist", { key: select.value }));
    } catch (error) {
      track(id, { running: false, message: String(error) });
    }
  };
  controls.set(id, ({ running, message }) => {
    busy(running);
    play.textContent = running ? "Berjalan…" : "▶  Mainkan";
    status.textContent = message;
  });
  play.onclick = async () => {
    if (isManual() && !manual.value.trim()) {
      manual.focus();
      return;
    }
    busy(true);
    status.textContent = "Menyiapkan game…";
    try {
      const state = await window.__TAURI__.core.invoke("play", {
        key: select.value,
        manualPath: isManual() ? manual.value.trim() : null,
      });
      track(id, state);
    } catch (error) {
      track(id, { running: false, message: String(error) });
    }
  };
}

function gameCard({ launch, title, steam_app_id, store, installation, result }) {
  const card = element("article", "", "game");
  const heading = element("div", "", "game-heading");
  const identity = document.createElement("div");
  identity.append(element("h2", title), element("p", steam_app_id ? `${store} · App ID ${steam_app_id}` : store));
  heading.append(identity);
  card.append(heading);
  if (installation) {
    const path = element("p", "Folder game · ", "detail");
    path.append(element("code", installation));
    card.append(path);
  }

  if (launch) launchControls(card, heading, launch, installation);
  const details = document.createElement("details");
  const summary = element("summary", "");
  details.append(summary);
  card.append(details);
  if (result.state !== "ready") {
    const [label, description] = messages[result.state];
    summary.append(element("span", label, `status ${result.state}`));
    details.append(element("p", result.message ?? description, "detail"));
    return card;
  }

  const count = result.locations.length;
  const candidates = result.locations.every((location) => location.source === "candidate");
  const label = candidates ? `${count} kandidat lokasi` : `${count} lokasi ditemukan`;
  summary.append(element("span", label, candidates ? "status unknown" : "status ready"));
  const list = document.createElement("ul");
  list.className = "locations";
  for (const location of result.locations) {
    const item = document.createElement("li");
    const source = { steam_cloud: "Data Steam Cloud", candidate: "Perlu diverifikasi", game_rule: "Folder save" };
    const label = location.profile ? `Profil ${location.profile} · ${source[location.source]}` : source[location.source];
    item.append(element("span", label));
    item.append(element("code", location.directory));
    list.append(item);
  }
  details.append(list);
  return card;
}

async function scan() {
  button.disabled = true;
  results.setAttribute("aria-busy", "true");
  feedback.textContent = "Mendeteksi game…";
  try {
    const invoke = window.__TAURI__?.core?.invoke;
    if (!invoke) {
      feedback.textContent = "Buka Aether Launcher desktop untuk memeriksa folder save.";
      return;
    }
    const { supported, games } = await invoke("scan_save_locations");
    controls.clear();
    results.replaceChildren(...games.map(gameCard));
    if (controls.size) void refreshSessions();
    if (!supported) {
      feedback.textContent = "Deteksi game dan lokasi save tersedia di Windows dan Linux.";
    } else if (!games.length) {
      feedback.textContent = "Belum ada game terdeteksi. Pastikan pustaka game bisa diakses.";
    } else {
      feedback.textContent = `${games.length} game terdeteksi.`;
    }
  } catch (error) {
    results.replaceChildren();
    feedback.textContent = `Deteksi gagal. ${String(error)}`;
  } finally {
    results.setAttribute("aria-busy", "false");
    button.disabled = false;
  }
}

button.addEventListener("click", scan);
void scan();

async function setupUpdates() {
  const api = window.__TAURI__;
  if (!api?.core?.invoke) return;
  const status = document.querySelector("#updateStatus");
  const channel = document.querySelector("#channel");
  const check = document.querySelector("#checkUpdate");
  const install = document.querySelector("#install");
  const later = document.querySelector("#later");
  const version = await api.core.invoke("launcher_version");
  document.querySelector("#version").textContent = "Aether " + version;
  channel.value = localStorage.getItem("channel") === "stable" ? "stable" : "alpha";
  let pending;
  function busy(value) {
    channel.disabled = check.disabled = install.disabled = later.disabled = value;
  }
  async function refresh(manual) {
    if (check.disabled) return;
    busy(true);
    install.hidden = later.hidden = true;
    status.textContent = "Memeriksa dan mengunduh update jika tersedia…";
    try {
      pending = await api.core.invoke("check_update", { channel: channel.value, manual });
      status.textContent = pending ? "Versi " + pending + " siap dipasang." : "Tidak ada versi lebih baru di kanal ini.";
      install.hidden = later.hidden = !pending;
    } catch (error) {
      status.textContent = "Update belum tersedia. " + String(error);
    } finally {
      busy(false);
    }
  }
  check.onclick = () => refresh(true);
  channel.onchange = () => {
    localStorage.setItem("channel", channel.value);
    void refresh(true);
  };
  later.onclick = () => {
    install.hidden = later.hidden = true;
    status.textContent = "Update ditunda. Pilih Cek update untuk melanjutkan.";
  };
  install.onclick = async () => {
    busy(true);
    status.textContent = "Memverifikasi dan memasang update…";
    try {
      await api.core.invoke("install_update", { version: pending });
    } catch (error) {
      status.textContent = String(error);
      busy(false);
    }
  };
  void refresh(false);
  setInterval(() => refresh(false), 12 * 60 * 60 * 1000);
}
void setupUpdates();
