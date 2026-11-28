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
  unsupported: ["Khusus Windows", "Deteksi save untuk game ini tersedia di Windows."],
  error: ["Folder gagal diperiksa", ""],
};

function gameCard({ title, steam_app_id, result }) {
  const card = element("article", "", "game");
  const heading = element("div", "", "game-heading");
  const identity = document.createElement("div");
  identity.append(element("h2", title), element("p", `Steam App ID ${steam_app_id}`));
  heading.append(identity);
  card.append(heading);

  if (result.state !== "ready") {
    const [label, description] = messages[result.state];
    heading.append(element("span", label, `status ${result.state}`));
    card.append(element("p", result.message ?? description, "detail"));
    return card;
  }

  const count = result.locations.length;
  heading.append(element("span", count === 1 ? "1 lokasi ditemukan" : `${count} profil ditemukan`, "status ready"));
  const list = document.createElement("ul");
  list.className = "locations";
  for (const location of result.locations) {
    const item = document.createElement("li");
    item.append(element("span", location.profile ? `Profil ${location.profile}` : "Folder save"));
    item.append(element("code", location.directory));
    list.append(item);
  }
  card.append(list);
  return card;
}

async function scan() {
  button.disabled = true;
  results.setAttribute("aria-busy", "true");
  feedback.textContent = "Memeriksa lokasi save…";
  try {
    const invoke = window.__TAURI__?.core?.invoke;
    if (!invoke) {
      feedback.textContent = "Buka Aether Launcher desktop untuk memeriksa folder save.";
      return;
    }
    const games = await invoke("scan_save_locations");
    results.replaceChildren(...games.map(gameCard));
    feedback.textContent = `${games.length} aturan game diperiksa.`;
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
