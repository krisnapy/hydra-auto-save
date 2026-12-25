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

function launchControls(card, heading, { id, choices, needs_runner }) {
  const status = element("p", "", "play-state");
  status.setAttribute("role", "status");
  if (!choices.length) {
    status.textContent = needs_runner
      ? "Pasang umu-launcher atau Wine, lalu periksa ulang. UMU dapat mengunduh Proton saat pertama digunakan."
      : "File game belum ditemukan. Periksa isi folder dan akses partisi.";
    card.append(status);
    return;
  }
  const play = element("button", "▶  Mainkan", "play");
  heading.append(play);
  const pref = "launch:" + id;
  const select = document.createElement("select");
  select.setAttribute("aria-label", "File game dan runner");
  for (const { key, executable, runner } of choices) {
    const option = element("option", [executable, runner].filter(Boolean).join(" · "));
    option.value = key;
    select.append(option);
  }
  const previous = localStorage.getItem(pref);
  if (choices.some(c => c.key === previous)) select.value = previous;
  const options = element("div", "", "play-options");
  if (choices.length > 1) options.append(select);
  else if (choices[0].executable) options.append(element("code", select.selectedOptions[0].textContent));
  const note = element("p", "");
  function updateNote() {
    note.textContent = choices[select.selectedIndex].runner === "UMU · Proton otomatis"
      ? "UMU dapat mengunduh Proton saat pertama digunakan." : "";
  }
  select.onchange = () => {
    localStorage.setItem(pref, select.value);
    updateNote();
  };
  updateNote();
  card.append(options, note, status);
  controls.set(id, ({ running, message }) => {
    play.disabled = select.disabled = running;
    play.textContent = running ? "Berjalan…" : "▶  Mainkan";
    status.textContent = message;
  });
  play.onclick = async () => {
    play.disabled = select.disabled = true;
    status.textContent = "Menyiapkan game…";
    try {
      track(id, await window.__TAURI__.core.invoke("play", { key: select.value }));
    } catch (error) {
      track(id, { running: false, message: String(error) });
      void refreshSessions();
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

  if (launch) launchControls(card, heading, launch);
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
