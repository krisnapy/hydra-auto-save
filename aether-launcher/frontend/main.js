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

function gameCard({ title, steam_app_id, store, installation, result }) {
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

  if (result.state !== "ready") {
    const [label, description] = messages[result.state];
    heading.append(element("span", label, `status ${result.state}`));
    card.append(element("p", result.message ?? description, "detail"));
    return card;
  }

  const count = result.locations.length;
  const candidates = result.locations.every((location) => location.source === "candidate");
  const label = candidates ? `${count} kandidat lokasi` : `${count} lokasi ditemukan`;
  heading.append(element("span", label, candidates ? "status unknown" : "status ready"));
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
  card.append(list);
  return card;
}

async function scan() {
  button.disabled = true;
  results.setAttribute("aria-busy", "true");
  feedback.textContent = "Mendeteksi game dan lokasi save…";
  try {
    const invoke = window.__TAURI__?.core?.invoke;
    if (!invoke) {
      feedback.textContent = "Buka Aether Launcher desktop untuk memeriksa folder save.";
      return;
    }
    const { supported, games } = await invoke("scan_save_locations");
    results.replaceChildren(...games.map(gameCard));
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
