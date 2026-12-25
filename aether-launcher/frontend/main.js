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

function gameCard({ title, steam_app_id, store, result }) {
  const card = element("article", "", "game");
  const heading = element("div", "", "game-heading");
  const identity = document.createElement("div");
  identity.append(element("h2", title), element("p", steam_app_id ? `Steam App ID ${steam_app_id}` : store));
  heading.append(identity);
  card.append(heading);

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
